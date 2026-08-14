use common::auth::{refreshtoken::RefreshToken, session::Session};
use dioxus::{fullstack::HttpError, prelude::*};

use crate::auth::{Auth, decode_claims};

impl Auth {
    pub(crate) async fn signout(&self, access_token: &str) -> Result<(), anyhow::Error> {
        match &self {
            Auth::SelfManaged { dec, .. } => {
                let Ok(claims) = decode_claims(dec, access_token) else {
                    return Err(HttpError{ status: StatusCode::BAD_REQUEST, message: Some("Invalid Bearer Token".into())}.into());
                };

                let mut auth_db = self.auth_db()?;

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
            },
            Auth::PolymerVCS { client } => {
                client.post("https://polymervcs.com/api/v1/signout")
                    .bearer_auth(access_token)
                    .send().await?
                    .error_for_status()?;
            },
        };

        Ok(())
    }
}