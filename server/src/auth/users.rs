use common::{auth::{INVITE_TOKEN_TTL, invitetoken::InviteToken, newuser::NewUser, permission::PermissionType, role::Role, user::User, userrole::UserRole}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use validator::Validate;

use crate::auth::{Auth, invite_ttl_days, invite_url, purge_user};

impl Auth {
     pub(crate) async fn get_all_users(&self, access_token: &str) -> Result<Vec<User>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::UserList].into()).await?;

        let mut auth_db = self.auth_db()?;

        Ok(User::all().exec(&mut auth_db).await?)
     } 

    pub(crate) async fn create_user(&self, access_token: &str, new_user: NewUser) -> Result<User, anyhow::Error> {
        let Auth::SelfManaged { mailer, base_url, .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let (invited_by, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&invited_by.id, &[PermissionType::UserCreate].into()).await?;

        let mut auth_db = self.auth_db()?;

        if let Err(_) = new_user.validate() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "A valid email address is required").into());
        }

        if User::filter_by_email(&new_user.email).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A user with that email address already exists").into());
        }

        let Some(role) = Role::filter_by_id(&new_user.role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "role_id no longer exists").into());
        };

        let now = Timestamp::now();
        let user_id = UserId::new(&now);
        let token = random_alphanumeric(128);

        let mut tx = auth_db.transaction().await?;
        let user: User = {
            let user = toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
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

        Ok(user)
    }

    pub(crate) async fn delete_user(&self, access_token: &str, user_id: UserId) -> Result<(), anyhow::Error> {
        let Auth::SelfManaged { mailer, base_url, .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let (deleted_by, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&deleted_by.id, &[PermissionType::UserDelete].into()).await?;

        let mut auth_db = self.auth_db()?;

        if deleted_by.id == user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot remove your own account").into());
        }

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        purge_user(&mut auth_db, user_id).await?;

        info!("{} removed user {}", deleted_by.email, user.email);

        Ok(())
    }
}
