use common::auth::IAuth;
use dioxus::{fullstack::extract::Extension, prelude::*};
#[cfg(feature = "server")]
use dioxus::fullstack::{TypedHeader, headers::{Authorization, authorization::Bearer}};

use crate::serverstate::ServerState;

#[post("/api/v1/signout", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_signout() -> Result<(), anyhow::Error> {
    Ok(server_state.auth.signout(authorization.token()).await?)
}
