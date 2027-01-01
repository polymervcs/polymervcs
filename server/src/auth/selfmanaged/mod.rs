pub(crate) mod authenticate;
pub(crate) mod blobs;
pub(crate) mod branch;
pub(crate) mod changepassword;
pub(crate) mod commit;
pub(crate) mod events;
pub(crate) mod init;
pub(crate) mod invite;
pub(crate) mod lastupdated;
pub(crate) mod lock;
pub(crate) mod lockrule;
pub(crate) mod merge;
pub(crate) mod passwordreset;
pub(crate) mod permissions;
pub(crate) mod profile;
pub(crate) mod refresh;
pub(crate) mod role;
pub(crate) mod servicetoken;
pub(crate) mod serviceuser;
pub(crate) mod signin;
pub(crate) mod signout;
pub(crate) mod sync;
pub(crate) mod updatenotice;
pub(crate) mod users;
pub(crate) mod webhook;

use std::{path::Path, sync::Arc, time::Duration};

use common::{auth::{INVITE_TOKEN_TTL, PASSWORD_RESET_TOKEN_TTL, REFRESH_TOKEN_TTL, invitetoken::InviteToken, linkdelivery::LinkDelivery, passwordresettoken::PasswordResetToken, permission::{Permission, PermissionType}, refreshtoken::RefreshToken, role::{ROLE_ADMIN_NAME, ROLE_DEVELOPER_DEFAULT_PERMISSIONS, ROLE_DEVELOPER_NAME, Role, RoleId}, rolepermission::RolePermission, servicetoken::ServiceToken, serviceuser::ServiceUser, session::Session, user::User, userrole::UserRole, webhook::Webhook}, db::user::UserId, migrations::migrate, paths::{server_auth_db_path, server_auth_dir, server_auth_secret_path}, random_alphanumeric};
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use enum_iterator::all;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Validation};
use toasty::{Db, Executor, migration::MigrationSet};
use toasty_driver_turso::Turso;
use tokio::spawn;
use url::{Host, Url};

use crate::{
    auth::SelfManaged,
    events::{accessdenials::AccessDenials, details::userdeleted::UserDeleted, event::Event, eventdetails::EventDetails, events::Events},
    mailer::build_mailer,
    serverconfig::smtpconfig::SMTP,
};

pub fn auth_models() -> toasty::ModelSet {
    toasty::models!(
        InviteToken,
        PasswordResetToken,
        Permission,
        RefreshToken,
        Role,
        RolePermission,
        ServiceToken,
        ServiceUser,
        Session,
        User,
        UserRole,
        Webhook,
    )
}

static AUTH_MIGRATIONS: MigrationSet = toasty::embed_migrations!("toasty/auth");

const AAL1: &str = "aal1";
const TOKEN_ISSUER: &str = "PolymerVCS Server";
const TOKEN_AUDIENCE: &str = "authenticated";
const REFRESH_TOKEN_LENGTH: usize = 128;
const LINK_TOKEN_LENGTH: usize = 32;

impl SelfManaged {
    pub(crate) async fn new(server_dir: &Path, smtp: &Option<SMTP>, base_url: &Url, webhook_private_addresses: bool, events: &Events) -> Result<Self, anyhow::Error> {
        info!("SelfManaged Auth initializing");
        let mut auth_db = Self::open_auth_db(server_dir).await?;
        Self::init_default_roles_and_permissions(&mut auth_db).await?;
        let auth_secret = Self::open_auth_secret(&server_auth_secret_path(server_dir), &mut auth_db).await?;
        let dummy_hash = bcrypt::hash(random_alphanumeric(32), bcrypt::DEFAULT_COST)?;
        let dec = DecodingKey::from_secret(auth_secret.as_bytes());
        let enc = EncodingKey::from_secret(auth_secret.as_bytes());
        let mailer = match smtp {
            Some(_) if !Self::has_domain(base_url) => {
                warn!("base_url {base_url} is not a domain name, no emails will be sent");
                None
            },
            Some(smtp) => Some(Arc::new(build_mailer(smtp)?)),
            None => {
                warn!("SMTP Server config is not defined, no emails will be sent");
                None
            },
        };
        
        Self::spawn_clear_expired(auth_db.clone());
        
        info!("SelfManaged Auth initialized");
        Ok(Self {
            dec,
            enc,
            auth_db,
            dummy_hash,
            mailer,
            base_url: base_url.clone(),
            webhook_private_addresses,
            events: events.clone(),
            access_denials: AccessDenials::new(events),
        })
    }
    fn has_domain(base_url: &Url) -> bool {
        match base_url.host() {
            Some(Host::Domain(domain)) => {
                let domain = domain.trim_end_matches('.');
                domain != "localhost" && !domain.ends_with(".localhost")
            },
            _ => false,
        }
    }

    async fn open_auth_secret(auth_secret_path: &Path, auth_db: &mut Db) -> Result<String, anyhow::Error>{
        if !tokio::fs::try_exists(auth_secret_path).await? {
            info!("Auth Secret does not exist (anymore?). Purging all current Sessions and RefreshTokens.");
            Session::all().delete().exec(auth_db).await?;
            RefreshToken::all().delete().exec(auth_db).await?;
            info!("All Sessions and RefreshTokens purged.");
            Self::generate_auth_secret(auth_secret_path).await?;
        };
        
        Ok(tokio::fs::read_to_string(auth_secret_path).await?)
    }

    async fn generate_auth_secret(auth_secret_path: &Path) -> Result<(), anyhow::Error>{
        let secret = random_alphanumeric(128);
        Ok(tokio::fs::write(auth_secret_path, secret.as_bytes()).await?)
    }

    fn decode_claims(&self, bearer: &Authorization<Bearer>) -> Result<common::auth::requiredclaims::RequiredClaims, anyhow::Error> {
        self.decode_claims_with_expiry_check(bearer, true)
    }

    // The refresh flow is expected to be handed an access token that has *already* expired -
    // that's the normal case it exists to handle, not an edge case. It still needs the
    // signature, issuer and audience to check out, and the claims to cross-reference against
    // the refresh token, so this only relaxes the `exp` check rather than skipping validation.
    fn decode_claims_allow_expired(&self, bearer: &Authorization<Bearer>) -> Result<common::auth::requiredclaims::RequiredClaims, anyhow::Error> {
        self.decode_claims_with_expiry_check(bearer, false)
    }

    fn decode_claims_with_expiry_check(&self, bearer: &Authorization<Bearer>, validate_exp: bool) -> Result<common::auth::requiredclaims::RequiredClaims, anyhow::Error> {
        use common::auth::requiredclaims::RequiredClaims;
        use dioxus::fullstack::HttpError;
        use jsonwebtoken::errors::ErrorKind;

        let mut validation = Validation::new(Algorithm::HS256);
        validation.set_issuer(&[TOKEN_ISSUER]);
        validation.set_audience(&[TOKEN_AUDIENCE]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.validate_exp = validate_exp;

        match jsonwebtoken::decode::<RequiredClaims>(bearer.token(), &self.dec, &validation) {
            Ok(decoded) => Ok(decoded.claims),
            // Surface expiry distinctly so clients know to refresh/re-authenticate instead of
            // treating it as an opaque server error.
            Err(err) if *err.kind() == ErrorKind::ExpiredSignature => {
                Err(HttpError { status: StatusCode::UNAUTHORIZED, message: Some("Access token has expired".into()) }.into())
            }
            Err(_) => {
                Err(HttpError { status: StatusCode::UNAUTHORIZED, message: Some("Invalid Bearer Token".into()) }.into())
            }
        }
    }

    fn invite_url(&self, token: &str) -> Result<Url, anyhow::Error> {
        Ok(self.base_url.join(&format!("/invite/{token}"))?)
    }

    fn password_reset_url(base_url: &Url, token: &str) -> Result<Url, anyhow::Error> {
        Ok(base_url.join(&format!("/resetpassword/{token}"))?)
    }

    // Used for both invite and password reset links
    fn new_link_token() -> String {
        random_alphanumeric(LINK_TOKEN_LENGTH)
    }

    // Link and service tokens are looked up by their hash, so it has to be unsalted; bcrypt's random salt would never match.
    // A fast hash is fine since the tokens are long and random rather than guessable passwords.
    fn hash_link_token(token: &str) -> String {
        blake3::hash(token.as_bytes()).to_hex().to_string()
    }

    async fn deliver_invite(&self, user: &User, token: &str) -> Result<LinkDelivery, anyhow::Error> {
        let link = self.invite_url(token)?.to_string();
        let Some(mailer) = &self.mailer else {
            warn!("SMTP is not configured, skipping the invite email to {}", user.email);
            return Ok(LinkDelivery::NoMailer { link });
        };
        match mailer.send_invite(&user.email, &link, Self::invite_ttl_days()).await {
            Ok(()) => Ok(LinkDelivery::Emailed),
            Err(err) => {
                error!("Could not send an invite to {}: {err:?}", user.email);
                Ok(LinkDelivery::EmailFailed { link })
            },
        }
    }

    async fn deliver_forced_password_reset(&self, user: &User, token: &str) -> Result<LinkDelivery, anyhow::Error> {
        let link = self.invite_url(token)?.to_string();
        let Some(mailer) = &self.mailer else {
            warn!("SMTP is not configured, skipping the forced password reset email to {}", user.email);
            return Ok(LinkDelivery::NoMailer { link });
        };
        match mailer.send_forced_password_reset(&user.email, &link, Self::invite_ttl_days()).await {
            Ok(()) => Ok(LinkDelivery::Emailed),
            Err(err) => {
                error!("Could not send a forced password reset to {}: {err:?}", user.email);
                Ok(LinkDelivery::EmailFailed { link })
            },
        }
    }

    async fn deliver_password_reset(&self, user: &User, token: &str) -> Result<LinkDelivery, anyhow::Error> {
        let link = Self::password_reset_url(&self.base_url, token)?.to_string();
        let Some(mailer) = &self.mailer else {
            warn!("SMTP is not configured, skipping the password reset email to {}", user.email);
            return Ok(LinkDelivery::NoMailer { link });
        };
        match mailer.send_password_reset(&user.email, &link, Self::password_reset_ttl_hours()).await {
            Ok(()) => Ok(LinkDelivery::Emailed),
            Err(err) => {
                error!("Could not send a password reset to {}: {err:?}", user.email);
                Ok(LinkDelivery::EmailFailed { link })
            },
        }
    }

    fn invite_ttl_days() -> i64 {
        (INVITE_TOKEN_TTL.as_secs() / (60 * 60 * 24)) as i64
    }

    fn password_reset_ttl_hours() -> i64 {
        (PASSWORD_RESET_TOKEN_TTL.as_secs() / (60 * 60)) as i64
    }

    // Used by both password resets and password changes.
    // Signs the user out everywhere, in case the old password leaked: deleting their Sessions also
    // invalidates every access token, since authenticate checks the token's Session still exists.
    async fn set_password_and_sign_out_everywhere(&self, user_id: UserId, password: &str) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        let now = jiff::Timestamp::now();
        let encrypted_password = bcrypt::hash(password, bcrypt::DEFAULT_COST)?;

        let mut tx = auth_db.transaction().await?;
        {
            toasty::update!(User::filter_by_id(user_id) {
                encrypted_password: encrypted_password,
                updated_at: now,
            }).exec(&mut tx).await?;
            PasswordResetToken::filter_by_user_id(user_id)
                .delete()
                .exec(&mut tx).await?;
            RefreshToken::filter(RefreshToken::fields().user_id().eq(user_id))
                .delete()
                .exec(&mut tx).await?;
            Session::filter(Session::fields().user_id().eq(user_id))
                .delete()
                .exec(&mut tx).await?;
        }
        Ok(tx.commit().await?)
    }

    async fn purge_user(&self, user_id: UserId, deleted_by: UserId) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        let mut tx = auth_db.transaction().await?;
        let event = {
            let Some(role) = User::filter_by_id(user_id).role().first().exec(&mut tx).await? else {
                return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
            };
            InviteToken::filter_by_user_id(user_id)
                .delete()
                .exec(&mut tx).await?;
            PasswordResetToken::filter_by_user_id(user_id)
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

            Event::new(None, Some(deleted_by), EventDetails::UserDeleted(UserDeleted { target_user_id: user_id, role: role.into() }))
        };
        tx.commit().await?;
        self.events.publish(event);

        Ok(())
    }

    async fn open_auth_db(server_dir: &Path) -> Result<toasty::Db, anyhow::Error> {    
        info!("Opening auth db");
        tokio::fs::create_dir_all(server_auth_dir(server_dir)).await?;
        let auth_db_path = server_auth_db_path(server_dir);
        let auth_db= toasty::Db::builder()
            .models(auth_models())
            .build(Turso::file(auth_db_path).concurrent_writes())
            .await?;
        migrate(&auth_db, &AUTH_MIGRATIONS).await?;
        Ok(auth_db)
    }

    async fn init_default_roles_and_permissions(auth_db: &mut Db) -> Result<(), anyhow::Error> {
        let mut tx = auth_db.transaction().await?; {
            let (role_admin, _) = Self::get_or_create_role(&mut tx, RoleId::ADMIN, ROLE_ADMIN_NAME).await?;
            let (role_developer, developer_created) = Self::get_or_create_role(&mut tx, RoleId::DEVELOPER, ROLE_DEVELOPER_NAME).await?;

            for permission_type in all::<PermissionType>() {
                let permission = match Self::get_or_create_permission(&mut tx, permission_type.clone()).await {
                    Ok(permission) => permission,
                    Err(err) => {
                        warn!("This auth db predates the {permission_type:?} permission, so no role can be granted it: {err}");
                        continue;
                    },
                };
                // Admins always have all permissions and cannot be edited
                Self::grant_permission(&mut tx, &role_admin.id, &permission.permission_type).await?;
                // Developers only get their defaults when the role is created, so edits to it survive restarts
                if developer_created && ROLE_DEVELOPER_DEFAULT_PERMISSIONS.contains(&permission.permission_type) {
                    Self::grant_permission(&mut tx, &role_developer.id, &permission.permission_type).await?;
                }
            }
        }
        Ok(tx.commit().await?)
    }

    async fn get_or_create_role(executor: &mut dyn Executor, id: RoleId, name: &str) -> Result<(Role, bool), anyhow::Error> {
        if let Some(role) = Role::filter(
                Role::fields().id().eq(&id)
                    .or(Role::fields().name().eq(name))
            ).first()
            .exec(&mut *executor).await? {
            return Ok((role, false));
        }

        Ok((toasty::create!(Role { id, name }).exec(executor).await?, true))
    }

    async fn get_or_create_permission(executor: &mut dyn Executor, permission_type: PermissionType) -> Result<Permission, anyhow::Error> {
        if let Some(permission) = Permission::filter_by_permission_type(permission_type.clone()).first().exec(&mut *executor).await? {
            return Ok(permission);
        }

        Ok(toasty::create!(Permission { permission_type }).exec(executor).await?)
    }

    async fn grant_permission(executor: &mut dyn Executor, role_id: &RoleId, permission_type: &PermissionType) -> Result<(), anyhow::Error> {
        let granted = RolePermission::filter_by_role_id_and_permission_type(*role_id, permission_type.clone())
            .first()
            .exec(&mut *executor).await?
            .is_some();

        if granted {
            return Ok(());
        }

        toasty::create!(RolePermission {
            role_id: *role_id,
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

            PasswordResetToken::filter(PasswordResetToken::fields().expires_at().le(now))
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
}

#[cfg(test)]
#[path = "../../../../test/server/unit/auth/selfmanaged.rs"]
mod tests;
