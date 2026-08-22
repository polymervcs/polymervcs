#[cfg(feature = "server")]
use dioxus::fullstack::extract::Extension;
use dioxus::prelude::*;

use common::db::op::lastupdated::last_updated;

#[get("/api/v1/last-updated", Extension(mut db): Extension<toasty::Db>)]
pub(crate) async fn get_last_updated() -> Result<jiff::Timestamp, anyhow::Error> {
    Ok(last_updated(&mut db).await?)
}
