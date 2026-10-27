#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::loginsession::LoginSession;
#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/invite/accept", Extension(auth): Extension<ServerAuth>)]
pub(crate) async fn post_accept_invite(token: String, password: String) -> Result<LoginSession, anyhow::Error> {
    Ok(auth.accept_invite(token, password).await?)
}
