use common::auth::{refreshtoken::RefreshToken, requiredclaims::RequiredClaims, session::Session};
use dioxus::{fullstack::{HttpError, headers::{Authorization, authorization::Bearer}}, prelude::*};

use crate::auth::SelfManaged;

struct Signout<S> { state: S }
struct SignoutBearerTokenIsValid<'a> { auth: &'a SelfManaged }
struct SignoutReady<'a> { auth: &'a SelfManaged, claims: RequiredClaims }

impl<'a> Signout<SignoutBearerTokenIsValid<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: SignoutBearerTokenIsValid { auth } }
    }
    pub fn check_bearer_token_is_valid(self, bearer: &Authorization<Bearer>) -> Result<Signout<SignoutReady<'a>>, anyhow::Error> {
        let Self { state: SignoutBearerTokenIsValid { auth } } = self;

        let Ok(claims) = auth.decode_claims(bearer) else {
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
    pub(crate) async fn signout(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        Signout::new(self)
            .check_bearer_token_is_valid(bearer)?
            .signout().await
    }
}
