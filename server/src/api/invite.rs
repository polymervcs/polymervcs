#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::loginsession::LoginSession;
#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;

#[post("/api/v1/invite/accept", server_state: Extension<ServerState>)]
pub(crate) async fn post_accept_invite(token: String, password: String) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.auth.accept_invite(token, password).await?)
}
