use common::auth::{IAuth, refreshtoken::RefreshToken, requiredclaims::RequiredClaims, session::Session};
use dioxus::{fullstack::HttpError, prelude::*};

use crate::auth::SelfManaged;

struct Signout<S> { state: S }
struct SignoutBearerTokenIsValid<'a> { auth: &'a SelfManaged }
struct SignoutReady<'a> { auth: &'a SelfManaged, claims: RequiredClaims }

impl<'a> Signout<SignoutBearerTokenIsValid<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: SignoutBearerTokenIsValid { auth } }
    }
    pub fn check(self, access_token: &str) -> Result<Signout<SignoutReady<'a>>, anyhow::Error> {
        let Self { state: SignoutBearerTokenIsValid { auth } } = self;

        let Ok(claims) = auth.decode_claims(access_token) else {
            return Err(HttpError{ status: StatusCode::BAD_REQUEST, message: Some("Invalid Bearer Token".into())}.into());
        };

        Ok(Signout { state: SignoutReady { auth, claims } })
    }
}

impl<'a> Signout<SignoutReady<'a>> {
    pub async fn signout(self) -> Result<(), anyhow::Error> {
        let Self { state: SignoutReady { auth, claims } } = self;
        let mut auth_db = auth.auth_db.clone();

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

        Ok(())
    }
}

impl SelfManaged {
    pub(crate) async fn signout(&self, access_token: &str) -> Result<(), anyhow::Error> {
        let bearer_token_is_valid = Signout::<SignoutBearerTokenIsValid>::new(self);
        let ready = bearer_token_is_valid.check(access_token)?;
        ready.signout().await
    }
}
