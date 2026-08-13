use dioxus::{fullstack::extract::Extension, prelude::*};
#[cfg(feature = "server")]
use dioxus::fullstack::{TypedHeader, headers::{Authorization, authorization::Bearer}};

use common::auth::permission::PermissionType;

use crate::serverstate::ServerState;

#[get("/api/permissions", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions() -> Result<Vec<PermissionType>, anyhow::Error> {
    Ok(server_state.auth.permissions(authorization.token()).await?)
}
