#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[post("/api/v1/signout", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_signout() -> Result<(), anyhow::Error> {
    Ok(auth.signout(authorization.token()).await?)
}
