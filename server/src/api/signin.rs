#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::{loginsession::LoginSession, wire::signin::Signin};
#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;

#[post("/api/v1/signin", server_state: Extension<crate::serverstate::ServerState>)]
pub(crate) async fn post_signin(signin: Signin) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.auth.signin(signin).await?)
}
