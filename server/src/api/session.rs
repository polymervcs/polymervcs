use dioxus::{fullstack::extract::Extension, prelude::*};

use crate::serverstate::ServerState;

#[post("/api/session/", server_state: Extension<ServerState>)]
pub(crate) async fn post_session(session_access_token: String) -> Result<bool, anyhow::Error> {
    Ok(server_state.auth.validate(&session_access_token).await?)
}
