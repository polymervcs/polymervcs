use common::auth::{IAuth, acceptinvite::AcceptInvite, invitetoken::InviteToken, loginsession::LoginSession};
use dioxus::{fullstack::extract::Extension, prelude::*};

use crate::serverstate::ServerState;

#[post("/api/v1/invite/accept", server_state: Extension<ServerState>)]
pub(crate) async fn post_accept_invite(accept_invite: AcceptInvite) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.auth.accept_invite(accept_invite).await?)
}
