use common::auth::signin::Signin;
use dioxus::{fullstack::extract::Extension, prelude::*};

use crate::serverstate::ServerState;

#[get("/api/needsinit", server_state: Extension<ServerState>)]
pub(crate) async fn get_needs_init() -> Result<bool, anyhow::Error> {
    Ok(server_state.login.needs_init().await?)
}

#[post("/api/init", server_state: Extension<ServerState>)]
pub(crate) async fn post_init(signin: Signin) -> Result<(), anyhow::Error> {
    Ok(server_state.login.init(signin).await?)
}