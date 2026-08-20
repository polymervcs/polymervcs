#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::user::UserId;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;

#[post("/api/v1/invite/?user_id", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_resend_invite(user_id: UserId) -> Result<(), anyhow::Error> {
    Ok(server_state.auth.resend_invite(authorization.token(), user_id).await?)
}