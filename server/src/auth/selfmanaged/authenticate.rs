use common::auth::{requiredclaims::RequiredClaims, session::Session, user::User};

use crate::auth::SelfManaged;

struct Authenticate<S> { state: S }
struct AuthenticateTokenIsValid<'a> { auth: &'a SelfManaged }
struct AuthenticateSessionExists { auth_db: toasty::Db, claims: RequiredClaims }
struct AuthenticateUserExists { auth_db: toasty::Db, claims: RequiredClaims, session: Session }

impl<'a> Authenticate<AuthenticateTokenIsValid<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: AuthenticateTokenIsValid { auth } }
    }
    pub fn check(self, bearer_token: &str) -> Result<Authenticate<AuthenticateSessionExists>, anyhow::Error> {
        let Self { state: AuthenticateTokenIsValid { auth } } = self;
        let claims = auth.decode_claims(bearer_token)?;
        let auth_db = auth.auth_db.clone();

        Ok(Authenticate { state: AuthenticateSessionExists { auth_db, claims } })
    }
}

impl Authenticate<AuthenticateSessionExists> {
    pub async fn check(self) -> Result<Option<Authenticate<AuthenticateUserExists>>, anyhow::Error> {
        let Self { state: AuthenticateSessionExists { mut auth_db, claims } } = self;

        let Some(session) = Session::filter_by_id(&claims.session_id).first().exec(&mut auth_db).await? else {
            return Ok(None);
        };

        Ok(Some(Authenticate { state: AuthenticateUserExists { auth_db, claims, session } }))
    }
}

impl Authenticate<AuthenticateUserExists> {
    pub async fn authenticate(self) -> Result<Option<(User, Session)>, anyhow::Error> {
        let Self { state: AuthenticateUserExists { mut auth_db, claims, session } } = self;

        let Some(user) = User::filter_by_id(claims.user_id).first().exec(&mut auth_db).await? else {
            return Ok(None);
        };

        Ok(Some((user, session)))
    }
}

impl SelfManaged {
    pub(crate) async fn authenticate(&self, bearer_token: &str) -> Result<Option<(User, Session)>, anyhow::Error> {
        let token_is_valid = Authenticate::<AuthenticateTokenIsValid>::new(self);
        let session_exists = token_is_valid.check(bearer_token)?;
        let Some(user_exists) = session_exists.check().await? else {
            return Ok(None);
        };
        user_exists.authenticate().await
    }
}
