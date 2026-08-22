#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::loginsession::LoginSession;
#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/signin", Extension(auth): Extension<ServerAuth>)]
pub(crate) async fn post_signin(email: String, password: String) -> Result<LoginSession, anyhow::Error> {
    Ok(auth.signin(email, password).await?)
}
