#[cfg(feature = "server")]
use common::{auth::IAuth, check_for_update};
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::prelude::*;
use semver::Version;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/update", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_update() -> Result<Option<Version>, anyhow::Error> {
    auth.authenticate(&bearer).await?;
    Ok(check_for_update().await?)
}
