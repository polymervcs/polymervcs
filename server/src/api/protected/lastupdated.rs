#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use common::db::op::lastupdated::last_updated;
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/last-updated",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_last_updated() -> Result<jiff::Timestamp, anyhow::Error> {
    auth.authorize_last_updated(&bearer).await?;
    Ok(last_updated(&mut db).await?)
}
