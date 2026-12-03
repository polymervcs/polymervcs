#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::loginsession::LoginSession;
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/password/change", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_change_password(current_password: String, new_password: String) -> Result<LoginSession, anyhow::Error> {
    Ok(auth.change_password(&bearer, current_password, new_password).await?)
}
