#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{invite::Invite, passwordreset::PasswordReset}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/passwordreset/?user_id", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_send_password_reset(user_id: UserId) -> Result<PasswordReset, anyhow::Error> {
    Ok(auth.send_password_reset(&bearer, user_id).await?)
}

#[post("/api/v1/passwordreset/force?user_id", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_force_password_reset(user_id: UserId) -> Result<Invite, anyhow::Error> {
    Ok(auth.force_password_reset(&bearer, user_id).await?)
}
