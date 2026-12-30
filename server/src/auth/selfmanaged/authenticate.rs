use std::time::Duration;

use common::auth::{caller::Caller, requiredclaims::RequiredClaims, servicetoken::{SERVICE_TOKEN_PREFIX, ServiceToken}, serviceuser::ServiceUser, session::Session, user::User};
use dioxus::{fullstack::{HttpError, headers::{Authorization, authorization::Bearer}}, prelude::*};
use jiff::Timestamp;

use crate::auth::SelfManaged;

struct Authenticate<S> { state: S }
struct AuthenticateTokenIsValid<'a> { auth: &'a SelfManaged }
struct AuthenticateSessionExists { auth_db: toasty::Db, claims: RequiredClaims }
struct AuthenticateUserExists { auth_db: toasty::Db, claims: RequiredClaims }

const MESSAGE: &str = "You are not signed in";

impl<'a> Authenticate<AuthenticateTokenIsValid<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: AuthenticateTokenIsValid { auth } }
    }

    pub fn check_bearer_token(self, bearer: &Authorization<Bearer>) -> Result<Authenticate<AuthenticateSessionExists>, anyhow::Error> {
        let Self { state: AuthenticateTokenIsValid { auth } } = self;
        let claims = auth.decode_claims(bearer)?;
        let auth_db = auth.auth_db.clone();
        Ok(Authenticate { state: AuthenticateSessionExists { auth_db, claims } })
    }
}

impl Authenticate<AuthenticateSessionExists> {
    pub async fn check_session_exists(self) -> Result<Authenticate<AuthenticateUserExists>, anyhow::Error> {
        let Self { state: AuthenticateSessionExists { mut auth_db, claims } } = self;

        if Session::filter_by_id(claims.session_id).first().exec(&mut auth_db).await?.is_none() {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some(MESSAGE.into())}.into());
        };

        Ok(Authenticate { state: AuthenticateUserExists { auth_db, claims } })
    }
}

impl Authenticate<AuthenticateUserExists> {
    pub async fn authenticate_user(self) -> Result<User, anyhow::Error> {
        let Self { state: AuthenticateUserExists { mut auth_db, claims } } = self;

        let Some(user) = User::filter_by_id(claims.user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some(MESSAGE.into())}.into());
        };

        // Users who haven't (re)chosen a password, such as after a forced reset, can't do anything yet
        if user.confirmed_at.is_none() {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some(MESSAGE.into())}.into());
        }

        Ok(user)
    }
}

struct AuthenticateService<S> { state: S }
struct AuthenticateServiceTokenExists { auth_db: toasty::Db }
struct AuthenticateServiceTokenIsNotExpired { auth_db: toasty::Db, service_token: ServiceToken }
struct AuthenticateServiceUserExists { auth_db: toasty::Db, service_token: ServiceToken }
struct AuthenticateServiceReady { auth_db: toasty::Db, service_token: ServiceToken, service_user: ServiceUser }

// Jobs can make many requests at once with the same token, and saving each would have them wait for one another
const LAST_USED_PRECISION: Duration = Duration::from_mins(1);

impl AuthenticateService<AuthenticateServiceTokenExists> {
    pub fn new(auth: &SelfManaged) -> Self {
        Self { state: AuthenticateServiceTokenExists { auth_db: auth.auth_db.clone() } }
    }

    pub async fn check_service_token_exists(self, token: &str) -> Result<AuthenticateService<AuthenticateServiceTokenIsNotExpired>, anyhow::Error> {
        let Self { state: AuthenticateServiceTokenExists { mut auth_db } } = self;
        let encrypted_token = SelfManaged::hash_link_token(token);

        let Some(service_token) = ServiceToken::filter_by_encrypted_token(encrypted_token).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::UNAUTHORIZED, "This service token is not valid").into());
        };

        Ok(AuthenticateService { state: AuthenticateServiceTokenIsNotExpired { auth_db, service_token } })
    }
}

impl AuthenticateService<AuthenticateServiceTokenIsNotExpired> {
    pub fn check_service_token_is_not_expired(self) -> Result<AuthenticateService<AuthenticateServiceUserExists>, anyhow::Error> {
        let Self { state: AuthenticateServiceTokenIsNotExpired { auth_db, service_token } } = self;

        if service_token.expires_at.is_some_and(|expires_at| expires_at <= Timestamp::now()) {
            return Err(HttpError::new(StatusCode::UNAUTHORIZED, "This service token has expired").into());
        }

        Ok(AuthenticateService { state: AuthenticateServiceUserExists { auth_db, service_token } })
    }
}

impl AuthenticateService<AuthenticateServiceUserExists> {
    pub async fn check_service_user_exists(self) -> Result<AuthenticateService<AuthenticateServiceReady>, anyhow::Error> {
        let Self { state: AuthenticateServiceUserExists { mut auth_db, service_token } } = self;

        let Some(service_user) = ServiceUser::filter_by_id(service_token.service_user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::UNAUTHORIZED, "This service token is not valid").into());
        };

        Ok(AuthenticateService { state: AuthenticateServiceReady { auth_db, service_token, service_user } })
    }
}

impl AuthenticateService<AuthenticateServiceReady> {
    pub async fn authenticate_service_user(self) -> ServiceUser {
        let Self { state: AuthenticateServiceReady { mut auth_db, service_token, service_user } } = self;

        let now = Timestamp::now();
        if service_token.last_used_at.is_none_or(|last_used_at| last_used_at <= now - LAST_USED_PRECISION) {
            let saved = toasty::update!(ServiceToken::filter_by_id(service_token.id) { last_used_at: now })
                .exec(&mut auth_db).await;
            // Only for people to look at, so not worth refusing the request for
            if let Err(err) = saved {
                warn!("Could not save when the {} token of {} was last used: {err}", service_token.name, service_user.name);
            }
        }

        service_user
    }
}

impl SelfManaged {
    pub(crate) async fn authenticate(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error> {
        if !bearer.token().starts_with(SERVICE_TOKEN_PREFIX) {
            return Ok(self.authenticate_user(bearer).await?.into());
        }

        Ok(AuthenticateService::new(self)
            .check_service_token_exists(bearer.token()).await?
            .check_service_token_is_not_expired()?
            .check_service_user_exists().await?
            .authenticate_service_user().await
            .into())
    }

    /// For what only someone who's signed in can do, such as changing their password.
    pub(crate) async fn authenticate_user(&self, bearer: &Authorization<Bearer>) -> Result<User, anyhow::Error> {
        if bearer.token().starts_with(SERVICE_TOKEN_PREFIX) {
            return Err(HttpError::new(StatusCode::FORBIDDEN, "Service tokens can't do that, only someone who's signed in can").into());
        }

        Authenticate::new(self)
            .check_bearer_token(bearer)?
            .check_session_exists().await?
            .authenticate_user().await
    }
}
