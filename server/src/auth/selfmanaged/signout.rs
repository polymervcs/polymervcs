use common::auth::{IAuth, refreshtoken::RefreshToken, session::Session};
use dioxus::{fullstack::HttpError, prelude::*};

use crate::auth::SelfManaged;

impl SelfManaged {
    pub(crate) async fn signout(&self, access_token: &str) -> Result<(), anyhow::Error> {
        let Ok(claims) = self.decode_claims(access_token) else {
            return Err(HttpError{ status: StatusCode::BAD_REQUEST, message: Some("Invalid Bearer Token".into())}.into());
        };

        let mut auth_db = self.auth_db.clone();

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