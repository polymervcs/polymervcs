#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::wire::signin::Signin;
#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;

#[get("/api/v1/needsinit", server_state: Extension<ServerState>)]
pub(crate) async fn get_needs_init() -> Result<bool, anyhow::Error> {
    Ok(server_state.auth.needs_init().await?)
}

#[post("/api/v1/init", server_state: Extension<ServerState>)]
pub(crate) async fn post_init(signin: Signin) -> Result<(), anyhow::Error> {
    Ok(server_state.auth.init(signin).await?)
}