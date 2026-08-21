#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;
use common::db::op::lastupdated::last_updated;

#[get("/api/v1/last-updated", server_state: Extension<ServerState>)]
pub(crate) async fn get_last_updated() -> Result<jiff::Timestamp, anyhow::Error> {
    let mut db = server_state.db.clone();
    Ok(last_updated(&mut db).await?)
}
