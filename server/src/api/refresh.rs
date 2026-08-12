use dioxus::{fullstack::extract::Extension, prelude::*};

use common::auth::loginsession::LoginSession;

use crate::serverstate::ServerState;

#[post("/api/refresh", server_state: Extension<ServerState>)]
pub(crate) async fn post_refresh(refresh_token: String) -> Result<LoginSession, anyhow::Error> {
    Ok(server_state.auth.refresh(&refresh_token).await?)
}
