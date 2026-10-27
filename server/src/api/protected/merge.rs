#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

// Merges run on the client, so this only checks the caller may start one before it does
#[post("/api/v1/merge/start",
    Extension(auth): Extension<ServerAuth>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_start_merge() -> Result<(), anyhow::Error> {
    Ok(auth.authorize_start_merge(&bearer).await?)
}
