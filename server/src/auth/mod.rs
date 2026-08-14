pub(crate) mod init;
pub(crate) mod invite;
pub(crate) mod permissions;
pub(crate) mod refresh;
pub(crate) mod role;
pub(crate) mod signin;
pub(crate) mod signout;
pub(crate) mod users;

use std::{path::PathBuf, time::Duration};

use common::{PVCS_ROOT_DIR, auth::{INVITE_TOKEN_TTL, REFRESH_TOKEN_TTL, invitetoken::InviteToken, permission::{Permission, PermissionType}, refreshtoken::RefreshToken, role::{ROLE_ADMIN_ID, ROLE_ADMIN_NAME, ROLE_DEVELOPER_NAME, Role, RoleId}, rolepermission::RolePermission, session::Session, user::User, userrole::UserRole}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use enum_iterator::all;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Validation};
use path_slash::PathBufExt;
use toasty::{Db, Executor};
use toasty_driver_turso::Turso;
use tokio::spawn;

use url::Url;

use crate::{mailer::{Mailer, build_mailer}, serverconfig::{logintype::LoginType, smtpconfig::SMTP}};

pub fn auth_models() -> toasty::ModelSet {
    toasty::models!(
        InviteToken,
        Permission,
        RefreshToken,
        Role,
        RolePermission,
        Session,
        User,
        UserRole,
    )
}

const AUTH_DIR: &str = "auth";
const AAL1: &str = "aal1";
const AAL2: &str = "aal2";
const TOKEN_ISSUER: &str = "PolymerVCS Server";
const TOKEN_AUDIENCE: &str = "authenticated";
const AUTH_SECRET_PATH: &str = "auth.secret";
const AUTH_DB_PATH: &str = "auth.db";
const REFRESH_TOKEN_LENGTH: usize = 128;

#[derive(Debug)]
pub(crate) enum Auth {
    SelfManaged {
        dec: DecodingKey,
        enc: EncodingKey,
        dummy_hash: String,
        auth_db : toasty::Db,
        mailer: Mailer,
        base_url: Url,
    },
    PolymerVCS { 
        client: reqwest::Client,
    }
}

impl Auth {
    pub(crate) async fn new(current_dir: &PathBuf, login_type: &LoginType, smtp: &Option<SMTP>, base_url: &Url) -> Result<Self, anyhow::Error> {
        Ok(match login_type {
            LoginType::SelfManaged => {
                info!("SelfManaged Auth initializing");
                let Some(smtp) = smtp else {
                    return Err(anyhow::anyhow!("SMTP Server config must be defined as environment variables or CLI arguments for SelfManaged servers"));
                };
                let mut auth_db = open_auth_db(current_dir).await?;
                init_default_roles_and_permissions(&mut auth_db).await?;
                let auth_secret = Self::open_auth_secret(&auth_secret_path(current_dir), &mut auth_db).await?;
                let dummy_hash = bcrypt::hash(random_alphanumeric(32), bcrypt::DEFAULT_COST)?;
                let dec = DecodingKey::from_secret(auth_secret.as_bytes());
                let enc = EncodingKey::from_secret(auth_secret.as_bytes());
                let mailer = build_mailer(smtp)?;
                
                spawn_clear_expired(auth_db.clone());
                
                info!("SelfManaged Auth initialized");
                Auth::SelfManaged {
                    dec,
                    enc,
                    auth_db,
                    dummy_hash,
                    mailer,
                    base_url: base_url.clone(),
                }
            },
            LoginType::PolymerVCS => {
                info!("PolymerVCS Auth initialized");  
                Auth::PolymerVCS {   
                    client: reqwest::Client::new()
                } 
            },
        })
    }

    async fn open_auth_secret(auth_secret_path: &PathBuf, auth_db: &mut Db) -> Result<String, anyhow::Error>{
        if !tokio::fs::try_exists(auth_secret_path).await? {
            info!("Auth Secret does not exist (anymore?). Purging all current Sessions and RefreshTokens.");
            Session::all().delete().exec(auth_db).await?;
            RefreshToken::all().delete().exec(auth_db).await?;
            info!("All Sessions and RefreshTokens purged.");
            Self::generate_auth_secret(auth_secret_path).await?;
        };
        
        Ok(tokio::fs::read_to_string(auth_secret_path).await?)
    }

    async fn generate_auth_secret(auth_secret_path: &PathBuf) -> Result<(), anyhow::Error>{
        let secret = random_alphanumeric(128);
        Ok(tokio::fs::write(auth_secret_path, secret.as_bytes()).await?)
    }

    async fn authenticate(&self, bearer_token: &str) -> Result<Option<(User, Session)>, anyhow::Error> {
        let Auth::SelfManaged { dec, auth_db, .. } = &self else {
            return Ok(None);
        };

        let claims =  decode_claims(dec, bearer_token)?;
        info!("decoded claims");

        let mut auth_db = auth_db.clone();

        let Some(session) = Session::filter_by_id(&claims.session_id).first().exec(&mut auth_db).await? else { 
            return Ok(None);
        };
        
        let Some(user) = User::filter_by_id(claims.user_id).first().exec(&mut auth_db).await? else {
            return Ok(None);
        };
        
        Ok(Some((user, session)))
    }

    fn auth_db(&self) -> Result<Db, anyhow::Error> {
        let Auth::SelfManaged { auth_db, .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        Ok(auth_db.clone())
    }
}

fn decode_claims(dec: &DecodingKey, access_token: &str) -> Result<common::auth::requiredclaims::RequiredClaims, anyhow::Error> {
    use common::auth::requiredclaims::RequiredClaims;

    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_issuer(&[TOKEN_ISSUER]);
    validation.set_audience(&[TOKEN_AUDIENCE]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);

    let decord = jsonwebtoken::decode::<RequiredClaims>(access_token, dec, &validation)?;
    Ok(decord.claims)
}

fn invite_url(base_url: &Url, token: &str) -> Result<Url, anyhow::Error> {
    Ok(base_url.join(&format!("/invite/{token}"))?)
}

fn invite_ttl_days() -> i64 {
    (INVITE_TOKEN_TTL.as_secs() / (60 * 60 * 24)) as i64
}

async fn purge_user(auth_db: &mut Db, user_id: UserId) -> Result<(), anyhow::Error> {
    let mut tx = auth_db.transaction().await?;
    {
        InviteToken::filter_by_user_id(user_id)
            .delete()
            .exec(&mut tx).await?;
        RefreshToken::filter(RefreshToken::fields().user_id().eq(user_id))
            .delete()
            .exec(&mut tx).await?;
        Session::filter(Session::fields().user_id().eq(user_id))
            .delete()
            .exec(&mut tx).await?;
        UserRole::filter_by_user_id(user_id)
            .delete()
            .exec(&mut tx).await?;
        User::filter_by_id(user_id)
            .delete()
            .exec(&mut tx).await?;
    }
    Ok(tx.commit().await?)
}

async fn open_auth_db(current_dir: &PathBuf) -> Result<toasty::Db, anyhow::Error> {    
    info!("Opening auth db");
    tokio::fs::create_dir_all(auth_db_dir(current_dir)).await?;
    let auth_db= toasty::Db::builder()
        .models(auth_models())
        .build(Turso::file(auth_db_path(current_dir)).concurrent_writes())
        .await?;
    let _ = auth_db.push_schema().await;
    Ok(auth_db)
}

async fn init_default_roles_and_permissions(auth_db: &mut Db) -> Result<(), anyhow::Error> {
    let mut tx = auth_db.transaction().await?; {
        let role_admin = get_or_create_role(&mut tx, ROLE_ADMIN_ID, ROLE_ADMIN_NAME).await?;
        let _role_developer = get_or_create_role(&mut tx, RoleId::default(), ROLE_DEVELOPER_NAME).await?;

        for permission_type in all::<PermissionType>() {
            let permission = match get_or_create_permission(&mut tx, permission_type.clone()).await {
                Ok(permission) => permission,
                Err(err) => {
                    warn!("This auth db predates the {permission_type:?} permission, so no role can be granted it: {err}");
                    continue;
                },
            };
            // Admins always have all permissions and cannot be edited
            grant_permission(&mut tx, &role_admin.id, &permission.permission_type).await?;
        }
    }
    Ok(tx.commit().await?)
}

async fn get_or_create_role(executor: &mut dyn Executor, id: RoleId, name: &str) -> Result<Role, anyhow::Error> {
    if let Some(role) = Role::filter(
            Role::fields().id().eq(&id)
                .or(Role::fields().name().eq(name))
        ).first()
        .exec(&mut *executor).await? {
        return Ok(role);
    }

    Ok(toasty::create!(Role { id, name }).exec(executor).await?)
}

async fn get_or_create_permission(executor: &mut dyn Executor, permission_type: PermissionType) -> Result<Permission, anyhow::Error> {
    if let Some(permission) = Permission::filter_by_permission_type(permission_type.clone()).first().exec(&mut *executor).await? {
        return Ok(permission);
    }

    Ok(toasty::create!(Permission { permission_type }).exec(executor).await?)
}

async fn grant_permission(executor: &mut dyn Executor, role_id: &RoleId, permission_type: &PermissionType) -> Result<(), anyhow::Error> {
    let granted = RolePermission::filter_by_role_id_and_permission_type(role_id.clone(), permission_type.clone())
        .first()
        .exec(&mut *executor).await?
        .is_some();

    if granted {
        return Ok(());
    }

    toasty::create!(RolePermission {
        role_id: role_id.clone(),
        permission_type: permission_type.clone(),
    }).exec(executor).await?;

    Ok(())
}

fn spawn_clear_expired(mut auth_db: Db) {
    async fn inner(auth_db: &mut Db) -> Result<(), anyhow::Error> {
        debug!("Clearning expired sessions and tokens");
        let now = jiff::Timestamp::now();

        let session_cutoff = now - REFRESH_TOKEN_TTL;

        Session::filter(
            Session::fields().refreshed_at().le(session_cutoff)
            .or(
                Session::fields().refreshed_at().is_none()
                .and(Session::fields().created_at().le(session_cutoff))
            ))
            .delete()
            .exec(auth_db).await?;

        RefreshToken::filter(RefreshToken::fields().expires_at().le(now))
            .delete()
            .exec(auth_db).await?;

        InviteToken::filter(InviteToken::fields().expires_at().le(now))
            .delete()
            .exec(auth_db).await?;

        Ok(())
    }

    spawn(async move {
        loop {
            if let Err(err) = inner(&mut auth_db).await {
                error!("{err}");
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

fn auth_db_dir(current_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(current_dir.join(PVCS_ROOT_DIR).join(AUTH_DIR).to_slash_lossy()))
}

fn auth_db_path(current_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(current_dir.join(PVCS_ROOT_DIR).join(AUTH_DIR).join(AUTH_DB_PATH).to_slash_lossy()))
}

fn auth_secret_path(current_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(current_dir.join(PVCS_ROOT_DIR).join(AUTH_DIR).join(AUTH_SECRET_PATH).to_slash_lossy()))
}