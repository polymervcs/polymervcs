#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::fullstack::{CborEncoding, Streaming};
use dioxus::prelude::*;

use common::clientargs::SyncResponse;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/sync",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_sync(since_revision: u64) -> Result<Streaming<SyncResponse, CborEncoding>, anyhow::Error> {
    auth.authorize_sync_db(&bearer).await?;
    let response = crate::db::op::sync::sync(&mut db, since_revision).await?;
    Ok(Streaming::spawn(move |tx| async move {
        #[expect(clippy::let_underscore_must_use, reason = "it only fails once the client has gone, when there's no one to send to")]
        let _ = tx.unbounded_send(response);
    }))
}
