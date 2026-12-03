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

#[get("/api/v1/passwordreset/available", Extension(auth): Extension<ServerAuth>)]
pub(crate) async fn get_can_request_password_reset() -> Result<bool, anyhow::Error> {
    Ok(auth.can_request_password_reset().await?)
}

#[post("/api/v1/passwordreset/request", Extension(auth): Extension<ServerAuth>)]
pub(crate) async fn post_request_password_reset(email: String) -> Result<(), anyhow::Error> {
    Ok(auth.request_password_reset(email).await?)
}
