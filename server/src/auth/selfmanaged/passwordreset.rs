use std::collections::HashSet;

use common::{auth::{caller::Caller, INVITE_TOKEN_TTL, PASSWORD_RESET_TOKEN_TTL, validate_password, invite::Invite, invitetoken::InviteToken, loginsession::LoginSession, passwordreset::PasswordReset, passwordresettoken::PasswordResetToken, permission::{Permission, PermissionType}, refreshtoken::RefreshToken, session::Session, user::User}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::{HttpError, headers::{Authorization, authorization::Bearer}}, prelude::*};
use jiff::Timestamp;

use crate::{
    auth::SelfManaged,
    events::{details::userpasswordreset::UserPasswordReset, event::Event, eventdetails::EventDetails, operation::Operation, userpasswordresetcause::UserPasswordResetCause},
};

struct ResetPassword<S> { state: S }
struct ResetPasswordTokenExists<'a> { auth: &'a SelfManaged }
struct ResetPasswordIsNotExpired { auth_db: toasty::Db, reset: PasswordResetToken }
struct ResetPasswordUserExists { auth_db: toasty::Db, reset: PasswordResetToken }
struct ResetPasswordIsPasswordValid { user: User }
struct ResetPasswordUpdateUser { user: User, password: String }

impl<'a> ResetPassword<ResetPasswordTokenExists<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: ResetPasswordTokenExists { auth } }
    }
    pub async fn check_reset_token_exists(self, token: &str) -> Result<ResetPassword<ResetPasswordIsNotExpired>, anyhow::Error> {
        let Self { state: ResetPasswordTokenExists { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        let encrypted_token = SelfManaged::hash_link_token(token);

        let Some(reset) = PasswordResetToken::filter_by_encrypted_token(encrypted_token).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This password reset link is not valid").into());
        };

        Ok(ResetPassword { state: ResetPasswordIsNotExpired { auth_db, reset } })
    }
}

impl ResetPassword<ResetPasswordIsNotExpired> {
    pub async fn check_reset_not_expired(self) -> Result<ResetPassword<ResetPasswordUserExists>, anyhow::Error> {
        let Self { state: ResetPasswordIsNotExpired { auth_db, reset } } = self;

        // spawn_clear_expired may not have run yet
        if reset.expires_at <= Timestamp::now() {
            return Err(HttpError::new(StatusCode::GONE, "This password reset link has expired").into());
        }

        Ok(ResetPassword { state: ResetPasswordUserExists { auth_db, reset } })
    }
}

impl ResetPassword<ResetPasswordUserExists> {
    pub async fn check_reset_user_exists(self) -> Result<ResetPassword<ResetPasswordIsPasswordValid>, anyhow::Error> {
        let Self { state: ResetPasswordUserExists { mut auth_db, reset } } = self;

        let Some(user) = User::filter_by_id(reset.user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This password reset link is no longer valid").into());
        };

        Ok(ResetPassword { state: ResetPasswordIsPasswordValid { user } })
    }
}

impl ResetPassword<ResetPasswordIsPasswordValid> {
    pub async fn check_password_valid(self, password: &str) -> Result<ResetPassword<ResetPasswordUpdateUser>, anyhow::Error> {
        let Self { state: ResetPasswordIsPasswordValid { user } } = self;

        if validate_password(password).is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        Ok(ResetPassword { state: ResetPasswordUpdateUser { user, password: password.to_string() } })
    }
}

impl ResetPassword<ResetPasswordUpdateUser> {
    pub async fn reset_password(self, auth: &SelfManaged) -> Result<User, anyhow::Error> {
        let Self { state: ResetPasswordUpdateUser { user, password } } = self;

        auth.set_password_and_sign_out_everywhere(user.id, &password).await?;
        auth.events.publish(Event::new(None, Some(user.id), EventDetails::UserPasswordReset(UserPasswordReset {
            cause: UserPasswordResetCause::LinkUsed,
            target_user_id: user.id,
        })));

        info!("{} reset their password", user.email);

        Ok(user)
    }
}

struct SendPasswordReset<S> { state: S }
struct SendPasswordResetIsAuthenticated<'a> { auth: &'a SelfManaged }
struct SendPasswordResetHasPermission<'a> { auth: &'a SelfManaged, resetter: Caller }
struct SendPasswordResetUserExists<'a> { auth: &'a SelfManaged, resetter: Caller }
struct SendPasswordResetIsConfirmed<'a> { auth: &'a SelfManaged, resetter: Caller, user: User }
struct SendPasswordResetOutranksUser<'a> { auth: &'a SelfManaged, resetter: Caller, user: User }
struct SendPasswordResetReady<'a> { auth: &'a SelfManaged, resetter: Caller, user: User }

impl<'a> SendPasswordReset<SendPasswordResetIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: SendPasswordResetIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<SendPasswordReset<SendPasswordResetHasPermission<'a>>, anyhow::Error> {
        let Self { state: SendPasswordResetIsAuthenticated { auth } } = self;
        let resetter = auth.authenticate(bearer).await?;
        Ok(SendPasswordReset { state: SendPasswordResetHasPermission { auth, resetter } })
    }
}

impl<'a> SendPasswordReset<SendPasswordResetHasPermission<'a>> {
    pub async fn check_has_permission(self) -> Result<SendPasswordReset<SendPasswordResetUserExists<'a>>, anyhow::Error> {
        let Self { state: SendPasswordResetHasPermission { auth, resetter } } = self;
        auth.check_permission_to(&resetter.id, Operation::SendPasswordReset, &[PermissionType::UserResetPassword].into()).await?;
        Ok(SendPasswordReset { state: SendPasswordResetUserExists { auth, resetter } })
    }
}

impl<'a> SendPasswordReset<SendPasswordResetUserExists<'a>> {
    pub async fn check_user_exists(self, user_id: UserId) -> Result<SendPasswordReset<SendPasswordResetIsConfirmed<'a>>, anyhow::Error> {
        let Self { state: SendPasswordResetUserExists { auth, resetter } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        Ok(SendPasswordReset { state: SendPasswordResetIsConfirmed { auth, resetter, user } })
    }
}

impl<'a> SendPasswordReset<SendPasswordResetIsConfirmed<'a>> {
    pub async fn check_is_confirmed(self) -> Result<SendPasswordReset<SendPasswordResetOutranksUser<'a>>, anyhow::Error> {
        let Self { state: SendPasswordResetIsConfirmed { auth, resetter, user } } = self;

        if user.confirmed_at.is_none() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "That user has not accepted their invite yet, resend it instead").into());
        }

        Ok(SendPasswordReset { state: SendPasswordResetOutranksUser { auth, resetter, user } })
    }
}

impl<'a> SendPasswordReset<SendPasswordResetOutranksUser<'a>> {
    pub async fn check_outranks_user(self) -> Result<SendPasswordReset<SendPasswordResetReady<'a>>, anyhow::Error> {
        let Self { state: SendPasswordResetOutranksUser { auth, resetter, user } } = self;
        auth.check_resetter_outranks(&resetter, Operation::SendPasswordReset, &user).await?;
        Ok(SendPasswordReset { state: SendPasswordResetReady { auth, resetter, user } })
    }
}

impl<'a> SendPasswordReset<SendPasswordResetReady<'a>> {
    pub async fn send(self) -> Result<PasswordReset, anyhow::Error> {
        let Self { state: SendPasswordResetReady { auth, resetter, user } } = self;

        let mut auth_db = auth.auth_db.clone();
        let now = Timestamp::now();
        let token = SelfManaged::new_link_token();

        let reset = toasty::create!(PasswordResetToken {
            encrypted_token: SelfManaged::hash_link_token(&token),
            user_id: user.id.clone(),
            created_at: now,
            expires_at: now + PASSWORD_RESET_TOKEN_TTL,
        }).exec(&mut auth_db).await?;

        let delivery = auth.deliver_password_reset(&user, &token).await?;

        PasswordResetToken::filter(
            PasswordResetToken::fields().user_id().eq(user.id)
            .and(PasswordResetToken::fields().id().ne(reset.id)))
            .delete()
            .exec(&mut auth_db).await?;

        info!("{} started a password reset for {}", resetter.name, user.email);

        Ok(PasswordReset { user, delivery })
    }
}

struct ForcePasswordReset<S> { state: S }
struct ForcePasswordResetIsAuthenticated<'a> { auth: &'a SelfManaged }
struct ForcePasswordResetHasPermission<'a> { auth: &'a SelfManaged, resetter: Caller }
struct ForcePasswordResetIsNotSelf<'a> { auth: &'a SelfManaged, resetter: Caller }
struct ForcePasswordResetUserExists<'a> { auth: &'a SelfManaged, resetter: Caller, user_id: UserId }
struct ForcePasswordResetIsConfirmed<'a> { auth: &'a SelfManaged, resetter: Caller, user: User }
struct ForcePasswordResetOutranksUser<'a> { auth: &'a SelfManaged, resetter: Caller, user: User }
struct ForcePasswordResetReady<'a> { auth: &'a SelfManaged, resetter: Caller, user: User }

impl<'a> ForcePasswordReset<ForcePasswordResetIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: ForcePasswordResetIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<ForcePasswordReset<ForcePasswordResetHasPermission<'a>>, anyhow::Error> {
        let Self { state: ForcePasswordResetIsAuthenticated { auth } } = self;
        let resetter = auth.authenticate(bearer).await?;
        Ok(ForcePasswordReset { state: ForcePasswordResetHasPermission { auth, resetter } })
    }
}

impl<'a> ForcePasswordReset<ForcePasswordResetHasPermission<'a>> {
    pub async fn check_has_permission(self) -> Result<ForcePasswordReset<ForcePasswordResetIsNotSelf<'a>>, anyhow::Error> {
        let Self { state: ForcePasswordResetHasPermission { auth, resetter } } = self;
        auth.check_permission_to(&resetter.id, Operation::ForcePasswordReset, &[PermissionType::UserResetPassword].into()).await?;
        Ok(ForcePasswordReset { state: ForcePasswordResetIsNotSelf { auth, resetter } })
    }
}

impl<'a> ForcePasswordReset<ForcePasswordResetIsNotSelf<'a>> {
    pub fn check_is_not_self(self, user_id: UserId) -> Result<ForcePasswordReset<ForcePasswordResetUserExists<'a>>, anyhow::Error> {
        let Self { state: ForcePasswordResetIsNotSelf { auth, resetter } } = self;

        if resetter.id == user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot force a reset of your own password").into());
        }

        Ok(ForcePasswordReset { state: ForcePasswordResetUserExists { auth, resetter, user_id } })
    }
}

impl<'a> ForcePasswordReset<ForcePasswordResetUserExists<'a>> {
    pub async fn check_user_exists(self) -> Result<ForcePasswordReset<ForcePasswordResetIsConfirmed<'a>>, anyhow::Error> {
        let Self { state: ForcePasswordResetUserExists { auth, resetter, user_id } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        Ok(ForcePasswordReset { state: ForcePasswordResetIsConfirmed { auth, resetter, user } })
    }
}

impl<'a> ForcePasswordReset<ForcePasswordResetIsConfirmed<'a>> {
    pub fn check_is_confirmed(self) -> Result<ForcePasswordReset<ForcePasswordResetOutranksUser<'a>>, anyhow::Error> {
        let Self { state: ForcePasswordResetIsConfirmed { auth, resetter, user } } = self;

        if user.confirmed_at.is_none() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "That user has not accepted their invite yet, resend it instead").into());
        }

        Ok(ForcePasswordReset { state: ForcePasswordResetOutranksUser { auth, resetter, user } })
    }
}

impl<'a> ForcePasswordReset<ForcePasswordResetOutranksUser<'a>> {
    pub async fn check_outranks_user(self) -> Result<ForcePasswordReset<ForcePasswordResetReady<'a>>, anyhow::Error> {
        let Self { state: ForcePasswordResetOutranksUser { auth, resetter, user } } = self;
        auth.check_resetter_outranks(&resetter, Operation::ForcePasswordReset, &user).await?;
        Ok(ForcePasswordReset { state: ForcePasswordResetReady { auth, resetter, user } })
    }
}

impl<'a> ForcePasswordReset<ForcePasswordResetReady<'a>> {
    // Puts the user back the way they were when first invited: no usable password, unconfirmed, signed out everywhere.
    // Unconfirmed users can't sign in, refresh or authenticate, so they're locked out until they accept the new invite.
    pub async fn force_reset(self) -> Result<Invite, anyhow::Error> {
        let Self { state: ForcePasswordResetReady { auth, resetter, user } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let token = SelfManaged::new_link_token();

        let mut tx = auth_db.transaction().await?;
        {
            toasty::update!(User::filter_by_id(user.id) {
                encrypted_password: bcrypt::hash(random_alphanumeric(32), bcrypt::DEFAULT_COST)?,
                confirmed_at: None,
                updated_at: now,
            }).exec(&mut tx).await?;
            PasswordResetToken::filter_by_user_id(user.id)
                .delete()
                .exec(&mut tx).await?;
            InviteToken::filter_by_user_id(user.id)
                .delete()
                .exec(&mut tx).await?;
            RefreshToken::filter(RefreshToken::fields().user_id().eq(user.id))
                .delete()
                .exec(&mut tx).await?;
            Session::filter(Session::fields().user_id().eq(user.id))
                .delete()
                .exec(&mut tx).await?;
            toasty::create!(InviteToken {
                encrypted_token: SelfManaged::hash_link_token(&token),
                user_id: user.id,
                created_at: now,
                expires_at: now + INVITE_TOKEN_TTL,
            }).exec(&mut tx).await?;
        }
        let event = Event::new(None, Some(resetter.id), EventDetails::UserPasswordReset(UserPasswordReset {
            cause: UserPasswordResetCause::Forced,
            target_user_id: user.id,
        }));
        tx.commit().await?;
        auth.events.publish(event);

        let Some(user) = User::filter_by_id(user.id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        let delivery = auth.deliver_forced_password_reset(&user, &token).await?;

        info!("{} forced a password reset for {}", resetter.name, user.email);

        Ok(Invite { user, delivery })
    }
}

impl SelfManaged {
    // Whoever resets a password may be handed the link, so they could take over the account.
    // Only allow it for users who can't do anything the resetter can't already do.
    async fn check_resetter_outranks(&self, resetter: &Caller, operation: Operation, user: &User) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();

        let user_permission_types: HashSet<PermissionType> = User::filter_by_id(user.id).role().permissions()
            .select(Permission::fields().permission_type())
            .exec(&mut auth_db).await?
            .into_iter().collect();

        self.check_permission_with_message(&resetter.id, operation, &user_permission_types, "You cannot reset the password of a user with permissions you do not have").await
    }

    pub(crate) async fn force_password_reset(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<Invite, anyhow::Error> {
        ForcePasswordReset::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission().await?
            .check_is_not_self(user_id)?
            .check_user_exists().await?
            .check_is_confirmed()?
            .check_outranks_user().await?
            .force_reset().await
    }

    pub(crate) async fn reset_password(&self, token: String, password: String) -> Result<LoginSession, anyhow::Error> {
        let user = ResetPassword::new(self)
            .check_reset_token_exists(&token).await?
            .check_reset_not_expired().await?
            .check_reset_user_exists().await?
            .check_password_valid(&password).await?
            .reset_password(self).await?;

        self.signin(user.email, password).await
    }

    pub(crate) async fn send_password_reset(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<PasswordReset, anyhow::Error> {
        SendPasswordReset::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission().await?
            .check_user_exists(user_id).await?
            .check_is_confirmed().await?
            .check_outranks_user().await?
            .send().await
    }
}

// Stops the forgot password form from being used to flood someone's inbox.
const REQUESTED_PASSWORD_RESET_COOLDOWN: std::time::Duration = std::time::Duration::from_mins(5);

impl SelfManaged {
    // Without a mailer the link could only be handed back to whoever asked, which would let anyone take over any account.
    pub(crate) async fn can_request_password_reset(&self) -> Result<bool, anyhow::Error> {
        Ok(self.mailer.is_some())
    }

    pub(crate) async fn request_password_reset(&self, email: String) -> Result<(), anyhow::Error> {
        let Some(mailer) = self.mailer.clone() else {
            return Err(HttpError::new(StatusCode::SERVICE_UNAVAILABLE, "This server cannot send emails, ask an administrator to reset your password").into());
        };

        // Done in the background and always answered the same way, so neither the response
        // nor how long it took reveals whether the email belongs to an account.
        let auth_db = self.auth_db.clone();
        let base_url = self.base_url.clone();
        tokio::spawn(async move {
            if let Err(err) = Self::send_requested_password_reset(auth_db, mailer, base_url, email).await {
                error!("Could not send a requested password reset: {err:?}");
            }
        });

        Ok(())
    }

    async fn send_requested_password_reset(mut auth_db: toasty::Db, mailer: std::sync::Arc<crate::mailer::Mailer>, base_url: url::Url, email: String) -> Result<(), anyhow::Error> {
        let Some(user) = User::filter_by_email(&email).first().exec(&mut auth_db).await? else {
            info!("Password reset requested for {email}, which has no account");
            return Ok(());
        };

        // Unconfirmed users haven't chosen a password yet, they need their invite resent instead
        if user.confirmed_at.is_none() {
            info!("Password reset requested for {}, who has not accepted their invite", user.email);
            return Ok(());
        }

        let now = Timestamp::now();
        let recent = PasswordResetToken::filter(
            PasswordResetToken::fields().user_id().eq(user.id)
            .and(PasswordResetToken::fields().created_at().gt(now - REQUESTED_PASSWORD_RESET_COOLDOWN)))
            .first()
            .exec(&mut auth_db).await?;
        if recent.is_some() {
            info!("Password reset requested for {}, but one was sent recently", user.email);
            return Ok(());
        }

        let token = Self::new_link_token();
        let link = Self::password_reset_url(&base_url, &token)?.to_string();

        let mut tx = auth_db.transaction().await?;
        let reset = {
            PasswordResetToken::filter_by_user_id(user.id)
                .delete()
                .exec(&mut tx).await?;
            toasty::create!(PasswordResetToken {
                encrypted_token: Self::hash_link_token(&token),
                user_id: user.id,
                created_at: now,
                expires_at: now + PASSWORD_RESET_TOKEN_TTL,
            }).exec(&mut tx).await?
        };
        tx.commit().await?;

        if let Err(err) = mailer.send_requested_password_reset(&user.email, &link, Self::password_reset_ttl_hours()).await {
            // Nobody has the link, so don't let it hold up another try
            PasswordResetToken::filter_by_id(reset.id)
                .delete()
                .exec(&mut auth_db).await?;
            return Err(err);
        }

        info!("{} requested a password reset", user.email);

        Ok(())
    }
}
