#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::caller::Caller;
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

/// Who the request is from. Unlike `/api/v1/users/me`, service tokens can use it too.
#[get("/api/v1/caller", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_caller() -> Result<Caller, anyhow::Error> {
    auth.authenticate(&bearer).await
}
