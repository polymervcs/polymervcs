#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;

#[post("/api/v1/signout", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_signout() -> Result<(), anyhow::Error> {
    Ok(server_state.auth.signout(authorization.token()).await?)
}
