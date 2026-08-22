#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::loginsession::LoginSession;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/refresh", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_refresh(refresh_token: String) -> Result<LoginSession, anyhow::Error> {
    Ok(auth.refresh(authorization.token(), &refresh_token).await?)
}
