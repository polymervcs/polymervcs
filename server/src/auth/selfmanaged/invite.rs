use common::{auth::{caller::Caller, validate_password, INVITE_TOKEN_TTL, invite::Invite, invitetoken::InviteToken, loginsession::LoginSession, permission::PermissionType, user::User, validation::password::Password}, db::user::UserId};
use dioxus::{fullstack::{HttpError, headers::{Authorization, authorization::Bearer}}, prelude::*};
use jiff::Timestamp;

use crate::{
    auth::SelfManaged,
    events::{
        details::{userjoined::UserJoined, userpasswordreset::UserPasswordReset},
        event::Event,
        eventdetails::EventDetails,
        events::Events,
        operation::Operation,
        userpasswordresetcause::UserPasswordResetCause,
    },
};

struct AcceptInvite<S> { state: S }
struct AcceptInviteTokenExists<'a> { auth: &'a SelfManaged }
struct AcceptInviteIsNotExpired { auth_db: toasty::Db, invite: InviteToken }
struct AcceptInviteUserExists { auth_db: toasty::Db, invite: InviteToken }
struct AcceptInviteIsPasswordValid { auth_db: toasty::Db, invite: InviteToken, user: User }
struct AcceptInviteUpdateUser { auth_db: toasty::Db, invite: InviteToken, user: User, password: Password }

impl<'a> AcceptInvite<AcceptInviteTokenExists<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: AcceptInviteTokenExists { auth } }
    }
    pub async fn check_invite_token_exists(self, token: &str) -> Result<AcceptInvite<AcceptInviteIsNotExpired>, anyhow::Error> {
        let Self { state: AcceptInviteTokenExists { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        let encrypted_token = SelfManaged::hash_link_token(token);

        let Some(invite) = InviteToken::filter_by_encrypted_token(encrypted_token).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This invite link is not valid").into());
        };

        Ok(AcceptInvite { state: AcceptInviteIsNotExpired { auth_db, invite } })
    }
}

impl AcceptInvite<AcceptInviteIsNotExpired> {
    pub async fn check_invite_not_expired(self) -> Result<AcceptInvite<AcceptInviteUserExists>, anyhow::Error> {
        let Self { state: AcceptInviteIsNotExpired { auth_db, invite } } = self;

        // spawn_clear_expired may not have run yet
        if invite.expires_at <= Timestamp::now() {
            return Err(HttpError::new(StatusCode::GONE, "This invite link has expired").into());
        }

        Ok(AcceptInvite { state: AcceptInviteUserExists { auth_db, invite } })
    }
}

impl AcceptInvite<AcceptInviteUserExists> {
    pub async fn check_invite_user_exists(self) -> Result<AcceptInvite<AcceptInviteIsPasswordValid>, anyhow::Error> {
        let Self { state: AcceptInviteUserExists { mut auth_db, invite } } = self;

        let Some(user) = User::filter_by_id(invite.user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "This invite is no longer valid").into());
        };

        Ok(AcceptInvite { state: AcceptInviteIsPasswordValid { auth_db, invite, user } })
    }
}

impl AcceptInvite<AcceptInviteIsPasswordValid> {
    pub async fn check_password_valid(self, password: &str) -> Result<AcceptInvite<AcceptInviteUpdateUser>, anyhow::Error> {
        let Self { state: AcceptInviteIsPasswordValid { auth_db, invite, user } } = self;

        let password = Password::new(password).ok().filter(|password| validate_password(password.expose_secret()).is_ok())
            .ok_or_else(|| HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak"))?;

        Ok(AcceptInvite { state: AcceptInviteUpdateUser { auth_db, invite, user, password } })
    }
}

impl AcceptInvite<AcceptInviteUpdateUser> {
    pub async fn accept_invite(self, events: &Events) -> Result<User, anyhow::Error> {
        let Self { state: AcceptInviteUpdateUser { mut auth_db, invite, user, password } } = self;

        let now = Timestamp::now();
        let mut tx = auth_db.transaction().await?;
        {
            toasty::update!(User::filter_by_id(user.id) {
                encrypted_password: bcrypt::hash(password.expose_secret(), bcrypt::DEFAULT_COST)?,
                confirmed_at: now,
                updated_at: now,
            }).exec(&mut tx).await?;
            InviteToken::filter_by_id(invite.id)
                .delete()
                .exec(&mut tx).await?;
        }
        let details = match user.last_sign_in_at {
            None => EventDetails::UserJoined(UserJoined { target_user_id: user.id }),
            Some(_) => EventDetails::UserPasswordReset(UserPasswordReset { cause: UserPasswordResetCause::LinkUsed, target_user_id: user.id }),
        };
        let event = Event::new(None, Some(user.id), details);
        tx.commit().await?;
        events.publish(event);

        info!("{} accepted their invite", user.email);

        Ok(user)
    }
}

struct ResendInvite<S> { state: S }
struct ResendInviteIsAuthenticated<'a> { auth: &'a SelfManaged }
struct ResendInviteHasPermission<'a> { auth: &'a SelfManaged, resender: Caller }
struct ResendInviteUserExists<'a> { auth: &'a SelfManaged, resender: Caller }
struct ResendInviteIsNotAccepted<'a> { auth: &'a SelfManaged, resender: Caller, user: User }
struct ResendInviteReady<'a> { auth: &'a SelfManaged, resender: Caller, user: User }

impl<'a> ResendInvite<ResendInviteIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: ResendInviteIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<ResendInvite<ResendInviteHasPermission<'a>>, anyhow::Error> {
        let Self { state: ResendInviteIsAuthenticated { auth } } = self;
        let resender = auth.authenticate(bearer).await?;
        Ok(ResendInvite { state: ResendInviteHasPermission { auth, resender } })
    }
}

impl<'a> ResendInvite<ResendInviteHasPermission<'a>> {
    pub async fn check_has_permission(self) -> Result<ResendInvite<ResendInviteUserExists<'a>>, anyhow::Error> {
        let Self { state: ResendInviteHasPermission { auth, resender, } } = self;
        auth.check_permission_to(&resender.id, Operation::ResendInvite, &[PermissionType::UserCreate].into()).await?;
        Ok(ResendInvite { state: ResendInviteUserExists { auth, resender } })
    }
}

impl<'a> ResendInvite<ResendInviteUserExists<'a>> {
    pub async fn check_user_exists(self, user_id: UserId) -> Result<ResendInvite<ResendInviteIsNotAccepted<'a>>, anyhow::Error> {
        let Self { state: ResendInviteUserExists { auth, resender } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        Ok(ResendInvite { state: ResendInviteIsNotAccepted { auth, resender, user } })
    }
}

impl<'a> ResendInvite<ResendInviteIsNotAccepted<'a>> {
    pub async fn check_has_not_accepted(self) -> Result<ResendInvite<ResendInviteReady<'a>>, anyhow::Error> {
        let Self { state: ResendInviteIsNotAccepted { auth, resender, user } } = self;

        if user.confirmed_at.is_some() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "That user has already accepted their invite").into());
        }

        Ok(ResendInvite { state: ResendInviteReady { auth, resender, user } })
    }
}

impl<'a> ResendInvite<ResendInviteReady<'a>> {
    pub async fn resend(self) -> Result<Invite, anyhow::Error> {
        let Self { state: ResendInviteReady { auth, resender, user } } = self;

        let mut auth_db = auth.auth_db.clone();
        let now = Timestamp::now();
        let token = SelfManaged::new_link_token();

        let invite = toasty::create!(InviteToken {
            encrypted_token: SelfManaged::hash_link_token(&token),
            user_id: user.id.clone(),
            created_at: now,
            expires_at: now + INVITE_TOKEN_TTL,
        }).exec(&mut auth_db).await?;

        let delivery = auth.deliver_invite(&user, &token).await?;

        InviteToken::filter(
            InviteToken::fields().user_id().eq(user.id)
            .and(InviteToken::fields().id().ne(invite.id)))
            .delete()
            .exec(&mut auth_db).await?;

        info!("{} resent the invite for {}", resender.name, user.email);

        Ok(Invite { user, delivery })
    }
}

impl SelfManaged {
    pub(crate) async fn accept_invite(&self, token: String, password: String) -> Result<LoginSession, anyhow::Error> {
        let user = AcceptInvite::new(self)
            .check_invite_token_exists(&token).await?
            .check_invite_not_expired().await?
            .check_invite_user_exists().await?
            .check_password_valid(&password).await?
            .accept_invite(&self.events).await?;

        self.signin(user.email, password).await
    }

    pub(crate) async fn resend_invite(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<Invite, anyhow::Error> {
        ResendInvite::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission().await?
            .check_user_exists(user_id).await?
            .check_has_not_accepted().await?
            .resend().await
    }
}
