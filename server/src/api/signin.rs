use dioxus::{fullstack::extract::Extension, prelude::*};

use common::auth::{loginsession::LoginSession, signin::Signin};

#[post("/api/signin", server_state: Extension<crate::serverstate::ServerState>)]
pub(crate) async fn post_signin(signin: Signin) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.login.signin(signin).await?)
}
