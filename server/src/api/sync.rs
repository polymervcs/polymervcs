#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::fullstack::{CborEncoding, Streaming};
use dioxus::prelude::*;

use common::clientargs::SyncResponse;

#[post("/api/v1/sync", Extension(mut db): Extension<toasty::Db>)]
pub(crate) async fn post_sync(since: jiff::Timestamp) -> Result<Streaming<SyncResponse, CborEncoding>, anyhow::Error> {
    let response = crate::db::op::sync::sync(&mut db, since).await?;
    Ok(Streaming::spawn(move |tx| async move {
        let _ = tx.unbounded_send(response);
    }))
}
