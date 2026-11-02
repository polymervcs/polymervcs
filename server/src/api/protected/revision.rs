#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use common::db::op::revision::revision;
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/revision",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_revision() -> Result<u64, anyhow::Error> {
    auth.authorize_last_updated(&bearer).await?;
    Ok(revision(&mut db).await?)
}
