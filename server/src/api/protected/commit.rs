#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::commit::CommitId;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::commit::edit_commit_message, serverstate::ServerState};

#[patch("/api/v1/commit/message", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn patch_commit_message(commit_id: CommitId, message: String) -> Result<(), anyhow::Error> {
    server_state.auth.authenticate(authorization.token()).await?.or_unauthorized("Not signed in")?;

    let mut db = server_state.db.clone();
    edit_commit_message(&mut db, commit_id, message).await?;

    Ok(())
}
