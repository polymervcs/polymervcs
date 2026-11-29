#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::loginsession::LoginSession;
#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/passwordreset/accept", Extension(auth): Extension<ServerAuth>)]
pub(crate) async fn post_reset_password(token: String, password: String) -> Result<LoginSession, anyhow::Error> {
    Ok(auth.reset_password(token, password).await?)
}
