use std::{path::PathBuf, time::Duration};

use common::{PVCS_ROOT_DIR, auth::{REFRESH_TOKEN_TTL, loginsession::LoginSession, permission::{Permission, PermissionType}, refreshtoken::RefreshToken, role::{ROLE_ADMIN_NAME, ROLE_DEVELOPER_NAME, Role}, rolepermission::RolePermission, session::Session, signin::{Signin, validate_password}, user::User, userrole::UserRole}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::{HttpError, OrHttpError}, prelude::*};
use jiff::Timestamp;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use path_slash::PathBufExt;
use toasty::Db;
use toasty_driver_turso::Turso;
use tokio::spawn;

use crate::{mailer::{Mailer, build_mailer}, serverconfig::{logintype::LoginType, smtpconfig::SMTP}};

pub fn auth_models() -> toasty::ModelSet {
    toasty::models!(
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

#[derive(Debug)]
pub(crate) enum Auth {
    SelfManaged {
        dec: DecodingKey,
        enc: EncodingKey, 
        dummy_hash: String,
        auth_db : toasty::Db,
        mailer: Mailer,
    },
    PolymerVCS { 
        client: reqwest::Client,
    }
}

impl Auth {
    pub(crate) async fn new(current_dir: &PathBuf, login_type: &LoginType, smtp: &Option<SMTP>) -> Result<Self, anyhow::Error> {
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

    pub(crate) async fn init(&self, signin: Signin) -> Result<(), anyhow::Error> {
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let mut auth_db = auth_db.clone();

        if User::all().first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Server already has at least one user").into());
        }

        if let Err(_) = validate_password(&signin.password) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        let admin_role = Role::get_by_name(&mut auth_db, ROLE_ADMIN_NAME).await?;
        
        let now = jiff::Timestamp::now();
        let user_id = UserId::new(&now);
        let mut tx = auth_db.transaction().await?;
        {
            toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
                role: "authenticated",
                email: &signin.email,
                encrypted_password: bcrypt::hash(&signin.password, bcrypt::DEFAULT_COST)?,
                created_at: now,
                updated_at: now,
                confirmed_at: Some(now),
            }).exec(&mut tx).await?;
            toasty::create!(UserRole {
                user_id,
                role_id: admin_role.id,
            }).exec(&mut tx).await?;
        }
        tx.commit().await?;

        // // A failed welcome email must not fail init - the user account already exists.
        // if let Err(e) = mailer.send_init_welcome(&signin.email).await {
        //     error!("Could not send welcome email to {}: {e:?}", signin.email);
        // }

        Ok(())
    }

    pub(crate) async fn needs_init(&self) -> Result<bool, anyhow::Error> {
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer: _ } = &self else {
            return Ok(false);
        };

        let mut auth_db = auth_db.clone();

        Ok(User::all().first().exec(&mut auth_db).await?.is_none())
    }

    pub(crate) async fn signin(&self, signin: Signin) -> Result<LoginSession, anyhow::Error> {
        Ok(match &self {
            Auth::SelfManaged { enc, dec: _, auth_db, dummy_hash, mailer: _ } => {
                use common::auth::{AUTH_TOKEN_TTL, requiredclaims::RequiredClaims};

                let mut auth_db = auth_db.clone();

                let Ok(user) = User::get_by_email(&mut auth_db, &signin.email).await else {
                    // Check against a dummy hash to prevent timing / enumeration attacks
                    let _ = bcrypt::verify(&signin.password, &dummy_hash);
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Incorrect Login".into())}.into());
                };

                if !bcrypt::verify(&signin.password, &user.encrypted_password)? {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Incorrect Login".into())}.into());
                }

                user.confirmed_at.or_unauthorized("User must confirm email.")?;

                let now = Timestamp::now();
                let expires_at = now + AUTH_TOKEN_TTL;
                let refresh_expires_at = now + REFRESH_TOKEN_TTL;

                let mut tx = auth_db.transaction().await?;
                let (session, refresh_token) = {
                    let session = toasty::create!(Session {
                        user_id: user.id.clone(),
                        created_at: now,
                        updated_at: now,
                        aal: AAL1,
                    }).exec(&mut tx).await?;
                    let refresh_token = toasty::create!(RefreshToken {
                        token: random_alphanumeric(32),
                        user_id: user.id.clone(),
                        session_id: session.id,
                        created_at: now,
                        expires_at: refresh_expires_at,
                    }).exec(&mut tx).await?;
                    (session, refresh_token)
                };
                tx.commit().await?;

                let access_token = jsonwebtoken::encode(
                    &Header::new(Algorithm::HS256),
                    &RequiredClaims {
                        iss: TOKEN_ISSUER.to_string(),
                        aud: TOKEN_AUDIENCE.to_string(),
                        exp: expires_at.as_second(),
                        iat: now.as_second(),
                        sub: user.id.clone(),
                        role: "authenticated".to_string(),
                        aal: AAL1.to_string(),
                        session_id: session.id,
                        email: user.email.clone(),
                        phone: "".to_string(),
                        is_anonymous: false,
                    },
                    enc,
                )?;

                LoginSession {
                    access_token,
                    token_type: "Bearer".to_string(),
                    expires_at,
                    refresh_token: refresh_token.token,
                    user,
                }
            },
            Auth::PolymerVCS { client } => {
                client.post("https://polymervcs.com/api/v1/signin")
                    .json(&signin)
                    .send().await?
                    .json::<LoginSession>().await?
            },
        })
    }

    pub(crate) async fn refresh(&self, refresh_token: &str) -> Result<LoginSession, anyhow::Error> {
        Ok(match &self {
            Auth::SelfManaged { enc, dec: _, auth_db, dummy_hash: _, mailer: _ } => {
                use common::auth::{AUTH_TOKEN_TTL, requiredclaims::RequiredClaims};

                let mut auth_db = auth_db.clone();

                let Some(current_token) = RefreshToken::filter(RefreshToken::fields().token().eq(refresh_token))
                    .first()
                    .exec(&mut auth_db).await? else {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                };

                let now = Timestamp::now();

                if current_token.revoked_at.is_some() {
                    warn!("Replayed RefreshToken presented for session {} - revoking the session", current_token.session_id);
                    let mut tx = auth_db.transaction().await?; {
                        RefreshToken::filter(RefreshToken::fields().session_id().eq(current_token.session_id))
                            .delete()
                            .exec(&mut tx).await?;
                        Session::filter_by_id(current_token.session_id)
                            .delete()
                            .exec(&mut tx).await?;
                    }
                    tx.commit().await?;

                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                }

                // spawn_clear_expired may not have run yet
                if current_token.expires_at <= now {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Expired Refresh Token".into())}.into());
                }

                let Some(session) = Session::filter_by_id(current_token.session_id)
                    .first()
                    .exec(&mut auth_db).await? else {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                };

                let Some(user) = User::filter_by_id(session.user_id.clone())
                    .first()
                    .exec(&mut auth_db).await? else {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                };

                user.confirmed_at.or_unauthorized("User must confirm email.")?;

                let expires_at = now + AUTH_TOKEN_TTL;
                let refresh_expires_at = now + REFRESH_TOKEN_TTL;
                let aal = session.aal.clone().unwrap_or(AAL1.to_string());

                let mut tx = auth_db.transaction().await?;
                let refresh_token = {
                    toasty::update!(RefreshToken::filter_by_id(current_token.id) {
                        revoked_at: now,
                    }).exec(&mut tx).await?;
                    toasty::update!(Session::filter_by_id(session.id) {
                        updated_at: now,
                        refreshed_at: now,
                    }).exec(&mut tx).await?;
                    toasty::create!(RefreshToken {
                        token: random_alphanumeric(32),
                        user_id: user.id.clone(),
                        session_id: session.id,
                        created_at: now,
                        expires_at: refresh_expires_at,
                    }).exec(&mut tx).await?
                };
                tx.commit().await?;

                
                let access_token = jsonwebtoken::encode(
                    &Header::new(Algorithm::HS256),
                    &RequiredClaims {
                        iss: TOKEN_ISSUER.to_string(),
                        aud: TOKEN_AUDIENCE.to_string(),
                        exp: expires_at.as_second(),
                        iat: now.as_second(),
                        sub: user.id.clone(),
                        role: "authenticated".to_string(),
                        aal,
                        session_id: session.id,
                        email: user.email.clone(),
                        phone: "".to_string(),
                        is_anonymous: false,
                    },
                    enc,
                )?;

                LoginSession {
                    access_token,
                    token_type: "Bearer".to_string(),
                    expires_at,
                    refresh_token: refresh_token.token,
                    user,
                }
            },
            Auth::PolymerVCS { client } => {
                client.post("https://polymervcs.com/api/v1/refresh")
                    .json(&refresh_token)
                    .send().await?
                    .json::<LoginSession>().await?
            },
        })
    }

    pub(crate) async fn validate(&self, access_token: &str) -> Result<bool, anyhow::Error> {
        use common::auth::requiredclaims::RequiredClaims;

        Ok(match &self {
            Auth::SelfManaged { dec, enc: _, auth_db, dummy_hash: _, mailer: _ } => {
                let mut validation = Validation::new(Algorithm::HS256);
                validation.set_issuer(&[TOKEN_ISSUER]);
                validation.set_audience(&[TOKEN_AUDIENCE]);
                validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);

                let Ok(token) = jsonwebtoken::decode::<RequiredClaims>(access_token, dec, &validation) else {
                    return Ok(false);
                };

                let mut auth_db = auth_db.clone();

                let Some(session) = Session::filter_by_id(token.claims.session_id)
                    .first()
                    .exec(&mut auth_db).await? else {
                    return Ok(false);
                };

                User::filter_by_id(session.user_id)
                    .first()
                    .exec(&mut auth_db).await?
                    .is_some()
            },
            Auth::PolymerVCS { client } => {
                client.get("https://polymervcs.com/api/v1/user")
                    .bearer_auth(access_token)
                    .send().await?
                    .status()
                    .is_success()
            },
        })
    }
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
        let role_admin = toasty::create!(Role {
            name: ROLE_ADMIN_NAME,
        }).exec(&mut tx).await?;
        let _role_developer = toasty::create!(Role {
            name: ROLE_DEVELOPER_NAME,
        }).exec(&mut tx).await?;

        let permission_user_create = toasty::create!(Permission {
            permission_type: PermissionType::UserCreate
        }).exec(&mut tx).await?;
        let permission_user_delete = toasty::create!(Permission {
            permission_type: PermissionType::UserDelete
        }).exec(&mut tx).await?;

        let _admins_user_create = toasty::create!(RolePermission {
            role_id: role_admin.id.clone(),
            permission_id: permission_user_create.id.clone(),
        }).exec(&mut tx).await?;
        let _admins_user_delete = toasty::create!(RolePermission {
            role_id: role_admin.id.clone(),
            permission_id: permission_user_delete.id.clone(),
        }).exec(&mut tx).await?;
    }
    Ok(tx.commit().await?)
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