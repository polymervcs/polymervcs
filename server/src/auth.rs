use std::{path::PathBuf, time::Duration};

use common::{PVCS_ROOT_DIR, auth::{INVITE_TOKEN_TTL, REFRESH_TOKEN_TTL, acceptinvite::AcceptInvite, invitetoken::InviteToken, loginsession::LoginSession, newuser::NewUser, permission::{Permission, PermissionId, PermissionType}, refreshtoken::RefreshToken, role::{ROLE_ADMIN_NAME, ROLE_DEVELOPER_NAME, Role, RoleId}, rolepermission::RolePermission, rolewithpermissions::RoleWithPermissions, session::Session, signin::{Signin, validate_password}, user::User, userrole::UserRole, userwithroles::UserWithRoles}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::{HttpError, OrHttpError}, prelude::*};
use enum_iterator::all;
use jiff::Timestamp;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use path_slash::PathBufExt;
use toasty::{Db, Executor};
use validator::Validate;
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

    pub(crate) async fn init(&self, signin: Signin) -> Result<(), anyhow::Error> {
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer, base_url: _ } = &self else {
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
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer: _, base_url: _ } = &self else {
            return Ok(false);
        };

        let mut auth_db = auth_db.clone();

        Ok(User::all().first().exec(&mut auth_db).await?.is_none())
    }

    pub(crate) async fn signin(&self, signin: Signin) -> Result<LoginSession, anyhow::Error> {
        Ok(match &self {
            Auth::SelfManaged { enc, dec: _, auth_db, dummy_hash, mailer: _, base_url: _ } => {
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
                        token: random_alphanumeric(REFRESH_TOKEN_LENGTH),
                        user_id: user.id.clone(),
                        session_id: session.id.clone(),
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
                        user_id: user.id,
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

    pub(crate) async fn refresh(&self, refresh_token: &str, bearer_token: &str) -> Result<LoginSession, anyhow::Error> {
        Ok(match &self {
            Auth::SelfManaged { enc, dec, auth_db, dummy_hash: _, mailer: _, base_url: _ } => {
                use common::auth::{AUTH_TOKEN_TTL, requiredclaims::RequiredClaims};

                let mut auth_db = auth_db.clone();

                let Some(refresh_token) = RefreshToken::filter(RefreshToken::fields().token().eq(refresh_token))
                    .first()
                    .exec(&mut auth_db).await? else {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                };

                let Ok(bearer_token_claims) = decode_claims(dec, bearer_token) else {
                    return Err(HttpError{ status: StatusCode::BAD_REQUEST, message: Some("Invalid Bearer Token".into())}.into());
                };

                if refresh_token.session_id != bearer_token_claims.session_id || refresh_token.user_id != bearer_token_claims.user_id {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Refresh Token does not match Bearer Token".into())}.into());
                };

                let session_id = refresh_token.session_id;
                let user_id = refresh_token.user_id;
                
                if refresh_token.revoked_at.is_some() {
                    warn!("Replayed RefreshToken presented for session {:?} - revoking the session", &session_id);
                    let mut tx = auth_db.transaction().await?; {
                        RefreshToken::filter(RefreshToken::fields().session_id().eq(&session_id))
                            .delete()
                            .exec(&mut tx).await?;
                        Session::filter_by_id(&session_id)
                            .delete()
                            .exec(&mut tx).await?;
                    }
                    tx.commit().await?;
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                }

                let now = Timestamp::now();

                // spawn_clear_expired may not have run yet
                if refresh_token.expires_at <= now {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Expired Refresh Token".into())}.into());
                }

                let (Some(session), Some(user)) = toasty::batch((
                    Session::filter_by_id(&session_id).first(),
                    User::filter_by_id(&user_id).first(),
                ))
                .exec(&mut auth_db).await? else {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                };

                user.confirmed_at.or_unauthorized("User must confirm email.")?;

                let expires_at = now + AUTH_TOKEN_TTL;
                let refresh_expires_at = now + REFRESH_TOKEN_TTL;

                let mut tx = auth_db.transaction().await?;
                let refresh_token = {
                    toasty::update!(RefreshToken::filter_by_id(refresh_token.id) {
                        revoked_at: now,
                    }).exec(&mut tx).await?;
                    toasty::update!(Session::filter_by_id(&session.id) {
                        updated_at: now,
                        refreshed_at: now,
                    }).exec(&mut tx).await?;
                    toasty::create!(RefreshToken {
                        token: random_alphanumeric(REFRESH_TOKEN_LENGTH),
                        user_id: user.id.clone(),
                        session_id: &session_id.clone(),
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
                        aal: session.aal.clone(),
                        user_id: user.id,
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

    pub(crate) async fn signout(&self, access_token: &str) -> Result<(), anyhow::Error> {
        match &self {
            Auth::SelfManaged { dec, .. } => {
                let Ok(claims) = decode_claims(dec, access_token) else {
                    return Err(HttpError{ status: StatusCode::BAD_REQUEST, message: Some("Invalid Bearer Token".into())}.into());
                };

                let mut auth_db = self.auth_db()?;

                let mut tx = auth_db.transaction().await?;
                {
                    RefreshToken::filter(RefreshToken::fields().session_id().eq(&claims.session_id))
                        .delete()
                        .exec(&mut tx).await?;
                    Session::filter_by_id(&claims.session_id)
                        .delete()
                        .exec(&mut tx).await?;
                }
                tx.commit().await?;

                info!("{} signed out", claims.email);
            },
            Auth::PolymerVCS { client } => {
                client.post("https://polymervcs.com/api/v1/signout")
                    .bearer_auth(access_token)
                    .send().await?
                    .error_for_status()?;
            },
        };

        Ok(())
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

    pub(crate) async fn permissions(&self, access_token: &str) -> Result<Vec<PermissionType>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Ok(Vec::new());
        };

        let (user, session) = self.authenticate(access_token).await?
            .or_unauthorized("Not signed in")?;

        permissions_of(&mut self.auth_db()?, &user.id).await
    }

    async fn require_permission(&self, access_token: &str, permission_type: PermissionType) -> Result<User, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let (user, session) = self.authenticate(access_token).await?
            .or_unauthorized("Not signed in")?;

        if !permissions_of(&mut self.auth_db()?, &user.id).await?.contains(&permission_type) {
            return Err(HttpError::new(StatusCode::FORBIDDEN, "You do not have permission to do that").into());
        }

        Ok(user)
    }

    pub(crate) async fn list_users(&self, access_token: &str) -> Result<Vec<UserWithRoles>, anyhow::Error> {
        self.require_permission(access_token, PermissionType::UserList).await?;

        let mut auth_db = self.auth_db()?;

        let mut users = User::all().exec(&mut auth_db).await?;
        users.sort_by(|a, b| a.email.cmp(&b.email));

        let mut users_with_roles = Vec::with_capacity(users.len());
        for user in users {
            let roles = roles_of(&mut auth_db, &user.id).await?;
            users_with_roles.push(UserWithRoles { user, roles });
        }

        Ok(users_with_roles)
    }

    pub(crate) async fn role_names(&self, access_token: &str) -> Result<Vec<String>, anyhow::Error> {
        self.require_permission(access_token, PermissionType::UserCreate).await?;

        Ok(Role::all().exec(&mut self.auth_db()?).await?
            .into_iter()
            .map(|role| role.name)
            .collect())
    }

    pub(crate) async fn list_role_permissions(&self, access_token: &str) -> Result<Vec<RoleWithPermissions>, anyhow::Error> {
        self.require_permission(access_token, PermissionType::PermissionList).await?;

        let mut auth_db = self.auth_db()?;

        let mut roles = Role::all().exec(&mut auth_db).await?;
        roles.sort_by(|a, b| a.name.cmp(&b.name));

        let mut roles_with_permissions = Vec::with_capacity(roles.len());
        for role in roles {
            let granted = permissions_of_role(&mut auth_db, &role.id).await?;
            roles_with_permissions.push(RoleWithPermissions {
                name: role.name,
                permissions: all::<PermissionType>()
                    .filter(|permission_type| granted.contains(permission_type))
                    .collect(),
            });
        }

        Ok(roles_with_permissions)
    }

    pub(crate) async fn set_role_permissions(&self, access_token: &str, role_with_permissions: RoleWithPermissions) -> Result<(), anyhow::Error> {
        let edited_by = self.require_permission(access_token, PermissionType::PermissionEdit).await?;

        let mut auth_db = self.auth_db()?;

        let Some(role) = Role::filter_by_name(&role_with_permissions.name).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        if role.name == ROLE_ADMIN_NAME {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The admin role always has every permission").into());
        }

        // Editing away your own hold on this page would leave nobody able to
        // undo it, so what the edit leaves you with has to still get you here.
        let mut own_permissions = Vec::new();
        for user_role in UserRole::filter_by_user_id(edited_by.id).exec(&mut auth_db).await? {
            if user_role.role_id == role.id {
                own_permissions.extend(role_with_permissions.permissions.iter().cloned());
            } else {
                own_permissions.extend(permissions_of_role(&mut auth_db, &user_role.role_id).await?);
            }
        }
        for required in [PermissionType::PermissionList, PermissionType::PermissionEdit] {
            if !own_permissions.contains(&required) {
                return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot take away your own permission to manage permissions").into());
            }
        }

        let mut wanted = Vec::with_capacity(role_with_permissions.permissions.len());
        for permission_type in role_with_permissions.permissions {
            let Some(permission) = Permission::filter_by_permission_type(permission_type).first().exec(&mut auth_db).await? else {
                return Err(HttpError::new(StatusCode::BAD_REQUEST, "Unknown permission").into());
            };
            if !wanted.contains(&permission.id) {
                wanted.push(permission.id);
            }
        }

        let granted = RolePermission::filter_by_role_id(role.id.clone()).exec(&mut auth_db).await?;

        let mut tx = auth_db.transaction().await?;
        {
            for role_permission in granted {
                if wanted.contains(&role_permission.permission_id) {
                    continue;
                }
                RolePermission::filter_by_role_id_and_permission_id(role.id.clone(), role_permission.permission_id)
                    .delete()
                    .exec(&mut tx).await?;
            }
            for permission_id in &wanted {
                grant_permission(&mut tx, &role.id, permission_id).await?;
            }
        }
        tx.commit().await?;

        info!("{} changed what the {} role can do", edited_by.email, role.name);

        Ok(())
    }

    pub(crate) async fn create_user(&self, access_token: &str, new_user: NewUser) -> Result<UserWithRoles, anyhow::Error> {
        let Auth::SelfManaged { mailer, base_url, .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let invited_by = self.require_permission(access_token, PermissionType::UserCreate).await?;

        let mut auth_db = self.auth_db()?;

        if let Err(_) = new_user.validate() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "A valid email address is required").into());
        }

        if User::filter_by_email(&new_user.email).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A user with that email address already exists").into());
        }

        let Some(role) = Role::filter_by_name(&new_user.role_name).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Unknown role").into());
        };

        let now = Timestamp::now();
        let user_id = UserId::new(&now);
        let token = random_alphanumeric(128);

        let mut tx = auth_db.transaction().await?;
        let user = {
            let user = toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
                role: "authenticated",
                email: &new_user.email,
                encrypted_password: bcrypt::hash(random_alphanumeric(32), bcrypt::DEFAULT_COST)?,
                created_at: now,
                updated_at: now,
            }).exec(&mut tx).await?;
            toasty::create!(UserRole {
                user_id: user_id.clone(),
                role_id: role.id.clone(),
            }).exec(&mut tx).await?;
            toasty::create!(InviteToken {
                encrypted_token: bcrypt::hash(&token, bcrypt::DEFAULT_COST)?,
                user_id,
                created_at: now,
                expires_at: now + INVITE_TOKEN_TTL,
            }).exec(&mut tx).await?;
            user
        };
        tx.commit().await?;

        if let Err(err) = mailer.send_invite(&user.email, invite_url(base_url, &token)?.as_str(), invite_ttl_days()).await {
            error!("Could not send an invite to {}: {err:?}", user.email);
            purge_user(&mut auth_db, user.id).await?;
            return Err(HttpError::new(StatusCode::BAD_GATEWAY, "The invite email could not be sent, so the user was not added").into());
        }

        info!("{} invited {}", invited_by.email, user.email);

        Ok(UserWithRoles { user, roles: vec![role.name] })
    }

    pub(crate) async fn resend_invite(&self, access_token: &str, user_id: UserId) -> Result<(), anyhow::Error> {
        let Auth::SelfManaged { mailer, base_url, .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let resent_by = self.require_permission(access_token, PermissionType::UserCreate).await?;

        let mut auth_db = self.auth_db()?;

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        if user.confirmed_at.is_some() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "That user has already accepted their invite").into());
        }

        let now = Timestamp::now();
        let token = random_alphanumeric(32);

        let invite = toasty::create!(InviteToken {
            encrypted_token: bcrypt::hash(&token, bcrypt::DEFAULT_COST)?,
            user_id,
            created_at: now,
            expires_at: now + INVITE_TOKEN_TTL,
        }).exec(&mut auth_db).await?;

        if let Err(err) = mailer.send_invite(&user.email, invite_url(base_url, &token)?.as_str(), invite_ttl_days()).await {
            error!("Could not resend an invite to {}: {err:?}", user.email);
            InviteToken::filter_by_id(invite.id)
                .delete()
                .exec(&mut auth_db).await?;
            return Err(HttpError::new(StatusCode::BAD_GATEWAY, "The invite email could not be sent").into());
        }

        InviteToken::filter(
            InviteToken::fields().user_id().eq(user_id)
            .and(InviteToken::fields().id().ne(invite.id)))
            .delete()
            .exec(&mut auth_db).await?;

        info!("{} resent the invite for {}", resent_by.email, user.email);

        Ok(())
    }

    pub(crate) async fn invite(&self, token: &str) -> Result<String, anyhow::Error> {
        let mut auth_db = self.auth_db()?;

        let invite = find_invite(&mut auth_db, token).await?;

        let Some(user) = User::filter_by_id(invite.user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This invite is no longer valid").into());
        };

        Ok(user.email)
    }

    pub(crate) async fn accept_invite(&self, accept: AcceptInvite) -> Result<LoginSession, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let mut auth_db = self.auth_db()?;

        let invite = find_invite(&mut auth_db, &accept.token).await?;

        if let Err(_) = accept.validate() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        let Some(user) = User::filter_by_id(invite.user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This invite is no longer valid").into());
        };

        let now = Timestamp::now();
        let mut tx = auth_db.transaction().await?;
        {
            toasty::update!(User::filter_by_id(user.id) {
                encrypted_password: bcrypt::hash(&accept.password, bcrypt::DEFAULT_COST)?,
                confirmed_at: now,
                updated_at: now,
            }).exec(&mut tx).await?;
            InviteToken::filter_by_id(invite.id)
                .delete()
                .exec(&mut tx).await?;
        }
        tx.commit().await?;

        info!("{} accepted their invite", user.email);

        self.signin(Signin { email: user.email, password: accept.password }).await
    }

    pub(crate) async fn delete_user(&self, access_token: &str, user_id: UserId) -> Result<(), anyhow::Error> {
        let deleted_by = self.require_permission(access_token, PermissionType::UserDelete).await?;

        if deleted_by.id == user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot remove your own account").into());
        }

        let mut auth_db = self.auth_db()?;

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        purge_user(&mut auth_db, user_id).await?;

        info!("{} removed user {}", deleted_by.email, user.email);

        Ok(())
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

async fn find_invite(auth_db: &mut Db, token: &str) -> Result<InviteToken, anyhow::Error> {
    let encrypted_token = bcrypt::hash(token, bcrypt::DEFAULT_COST)?;
    
    let Some(invite) = InviteToken::filter_by_encrypted_token(encrypted_token).first().exec(&mut *auth_db).await? else {
        return Err(HttpError::new(StatusCode::NOT_FOUND, "This invite link is not valid").into());
    };

    // spawn_clear_expired may not have run yet
    if invite.expires_at <= Timestamp::now() {
        return Err(HttpError::new(StatusCode::GONE, "This invite link has expired").into());
    }

    Ok(invite)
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

async fn roles_of(auth_db: &mut Db, user_id: &UserId) -> Result<Vec<String>, anyhow::Error> {
    let user_roles = UserRole::filter_by_user_id(*user_id).exec(&mut *auth_db).await?;

    let mut role_names = Vec::with_capacity(user_roles.len());
    for user_role in user_roles {
        let Some(role) = Role::filter_by_id(user_role.role_id).first().exec(&mut *auth_db).await? else {
            continue;
        };
        role_names.push(role.name);
    }

    Ok(role_names)
}

async fn permissions_of(auth_db: &mut Db, user_id: &UserId) -> Result<Vec<PermissionType>, anyhow::Error> {
    info!("permissions_of");
    let user_roles = UserRole::filter_by_user_id(*user_id).exec(&mut *auth_db).await?;

    let mut permission_types = Vec::new();
    for user_role in user_roles {
        for permission_type in permissions_of_role(&mut *auth_db, &user_role.role_id).await? {
            if !permission_types.contains(&permission_type) {
                permission_types.push(permission_type);
            }
        }
    }

    Ok(permission_types)
}

async fn permissions_of_role(auth_db: &mut Db, role_id: &RoleId) -> Result<Vec<PermissionType>, anyhow::Error> {
    let role_permissions = RolePermission::filter_by_role_id(role_id.clone()).exec(&mut *auth_db).await?;

    let mut permission_types = Vec::with_capacity(role_permissions.len());
    for role_permission in role_permissions {
        let Some(permission) = Permission::filter_by_id(role_permission.permission_id).first().exec(&mut *auth_db).await? else {
            continue;
        };
        if !permission_types.contains(&permission.permission_type) {
            permission_types.push(permission.permission_type);
        }
    }

    Ok(permission_types)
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
        let role_admin = get_or_create_role(&mut tx, ROLE_ADMIN_NAME).await?;
        let _role_developer = get_or_create_role(&mut tx, ROLE_DEVELOPER_NAME).await?;

        for permission_type in all::<PermissionType>() {
            let permission = match get_or_create_permission(&mut tx, permission_type.clone()).await {
                Ok(permission) => permission,
                Err(err) => {
                    warn!("This auth db predates the {permission_type:?} permission, so no role can be granted it: {err}");
                    continue;
                },
            };
            // Admins always have all permissions and cannot be edited
            grant_permission(&mut tx, &role_admin.id, &permission.id).await?;
        }
    }
    Ok(tx.commit().await?)
}

async fn get_or_create_role(executor: &mut dyn Executor, name: &str) -> Result<Role, anyhow::Error> {
    if let Some(role) = Role::filter_by_name(name).first().exec(&mut *executor).await? {
        return Ok(role);
    }

    Ok(toasty::create!(Role { name }).exec(executor).await?)
}

async fn get_or_create_permission(executor: &mut dyn Executor, permission_type: PermissionType) -> Result<Permission, anyhow::Error> {
    if let Some(permission) = Permission::filter_by_permission_type(permission_type.clone()).first().exec(&mut *executor).await? {
        return Ok(permission);
    }

    Ok(toasty::create!(Permission { permission_type }).exec(executor).await?)
}

async fn grant_permission(executor: &mut dyn Executor, role_id: &RoleId, permission_id: &PermissionId) -> Result<(), anyhow::Error> {
    let granted = RolePermission::filter_by_role_id_and_permission_id(role_id.clone(), permission_id.clone())
        .first()
        .exec(&mut *executor).await?
        .is_some();

    if granted {
        return Ok(());
    }

    toasty::create!(RolePermission {
        role_id: role_id.clone(),
        permission_id: permission_id.clone(),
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