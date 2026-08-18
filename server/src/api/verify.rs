use dioxus::{fullstack::extract::Extension, prelude::*};

use crate::serverstate::ServerState;

#[post("/api/v1/verify", server_state: Extension<ServerState>)]
pub(crate) async fn post_send_verification_email(email: String) -> Result<(), anyhow::Error> {
    Ok(())
    //Ok(server_state.login.send_verification(&email).await?)
}
