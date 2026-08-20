#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::{loginsession::LoginSession, wire::acceptinvite::AcceptInvite};
#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;

#[post("/api/v1/invite/accept", server_state: Extension<ServerState>)]
pub(crate) async fn post_accept_invite(accept_invite: AcceptInvite) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.auth.accept_invite(accept_invite).await?)
}
