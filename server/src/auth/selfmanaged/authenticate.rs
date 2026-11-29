use common::auth::{requiredclaims::RequiredClaims, session::Session, user::User};
use dioxus::{fullstack::{HttpError, headers::{Authorization, authorization::Bearer}}, prelude::*};

use crate::auth::SelfManaged;

struct Authenticate<S> { state: S }
struct AuthenticateTokenIsValid<'a> { auth: &'a SelfManaged }
struct AuthenticateSessionExists { auth_db: toasty::Db, claims: RequiredClaims }
struct AuthenticateUserExists { auth_db: toasty::Db, claims: RequiredClaims, session: Session }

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

        let Some(session) = Session::filter_by_id(&claims.session_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some(MESSAGE.into())}.into());
        };

        Ok(Authenticate { state: AuthenticateUserExists { auth_db, claims, session } })
    }
}

impl Authenticate<AuthenticateUserExists> {
    pub async fn authenticate_user(self) -> Result<(User, Session), anyhow::Error> {
        let Self { state: AuthenticateUserExists { mut auth_db, claims, session } } = self;

        let Some(user) = User::filter_by_id(claims.user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some(MESSAGE.into())}.into());
        };

        // Users who haven't (re)chosen a password, such as after a forced reset, can't do anything yet
        if user.confirmed_at.is_none() {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some(MESSAGE.into())}.into());
        }

        Ok((user, session))
    }
}

impl SelfManaged {
    pub(crate) async fn authenticate(&self, bearer: &Authorization<Bearer>) -> Result<(User, Session), anyhow::Error> {
        Ok(Authenticate::new(self)
            .check_bearer_token(bearer)?
            .check_session_exists().await?
            .authenticate_user().await?)
    }
}
