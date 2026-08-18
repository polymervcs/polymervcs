use dioxus::{fullstack::extract::Extension, prelude::*};

use common::auth::{IAuth, loginsession::LoginSession, signin::Signin};

#[post("/api/v1/signin", server_state: Extension<crate::serverstate::ServerState>)]
pub(crate) async fn post_signin(signin: Signin) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.auth.signin(signin).await?)
}
