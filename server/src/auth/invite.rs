use common::{auth::{INVITE_TOKEN_TTL, acceptinvite::AcceptInvite, invitetoken::InviteToken, loginsession::LoginSession, permission::PermissionType, signin::Signin, user::User}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use validator::Validate as _;

use crate::auth::{Auth, invite_ttl_days, invite_url};

impl Auth {
    pub(crate) async fn accept_invite(&self, accept_invite: AcceptInvite) -> Result<LoginSession, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let mut auth_db = self.auth_db()?;
    
        let encrypted_token = bcrypt::hash(&accept_invite.token, bcrypt::DEFAULT_COST)?;
        
        let Some(invite) = InviteToken::filter_by_encrypted_token(encrypted_token).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This invite link is not valid").into());
        };

        // spawn_clear_expired may not have run yet
        if invite.expires_at <= Timestamp::now() {
            return Err(HttpError::new(StatusCode::GONE, "This invite link has expired").into());
        }

        let Some(user) = User::filter_by_id(invite.user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This invite is no longer valid").into());
        };

        if let Err(_) = accept_invite.validate() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }        

        let now = Timestamp::now();
        let mut tx = auth_db.transaction().await?;
        {
            toasty::update!(User::filter_by_id(user.id) {
                encrypted_password: bcrypt::hash(&accept_invite.password, bcrypt::DEFAULT_COST)?,
                confirmed_at: now,
                updated_at: now,
            }).exec(&mut tx).await?;
            InviteToken::filter_by_id(invite.id)
                .delete()
                .exec(&mut tx).await?;
        }
        tx.commit().await?;

        info!("{} accepted their invite", user.email);

        self.signin(Signin { email: user.email, password: accept_invite.password }).await
    }

    pub(crate) async fn resend_invite(&self, access_token: &str, user_id: UserId) -> Result<(), anyhow::Error> {
        let Auth::SelfManaged { mailer, base_url, .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let (resender, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&resender.id, &[PermissionType::UserCreate].into()).await?;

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

        info!("{} resent the invite for {}", resender.email, user.email);

        Ok(())
    }

}