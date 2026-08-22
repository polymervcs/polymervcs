#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::fullstack::{CborEncoding, Streaming};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;
use common::client::syncdb::SyncResponse;

#[post("/api/v1/sync", server_state: Extension<ServerState>)]
pub(crate) async fn post_sync(since: jiff::Timestamp) -> Result<Streaming<SyncResponse, CborEncoding>, anyhow::Error> {
    let mut db = server_state.db.clone();
    let response = crate::db::op::sync::sync(&mut db, since).await?;
    Ok(Streaming::spawn(move |tx| async move {
        let _ = tx.unbounded_send(response);
    }))
}
