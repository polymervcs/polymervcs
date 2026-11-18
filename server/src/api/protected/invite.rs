#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::invite::Invite, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/invite/?user_id", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_resend_invite(user_id: UserId) -> Result<Invite, anyhow::Error> {
    Ok(auth.resend_invite(&bearer, user_id).await?)
}