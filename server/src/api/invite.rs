use common::auth::{acceptinvite::AcceptInvite, loginsession::LoginSession};
use dioxus::{fullstack::extract::Extension, prelude::*};

use crate::serverstate::ServerState;

#[post("/api/invite", server_state: Extension<ServerState>)]
pub(crate) async fn post_invite(invite_token: String) -> Result<String, anyhow::Error> {
    Ok(server_state.auth.invite(&invite_token).await?)
}

#[post("/api/invite/accept", server_state: Extension<ServerState>)]
pub(crate) async fn post_accept_invite(accept_invite: AcceptInvite) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.auth.accept_invite(accept_invite).await?)
}
