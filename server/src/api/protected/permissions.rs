use dioxus::{fullstack::extract::Extension, prelude::*};
#[cfg(feature = "server")]
use dioxus::fullstack::{TypedHeader, headers::{Authorization, authorization::Bearer}};

use common::auth::{permission::PermissionType, rolewithpermissions::RoleWithPermissions};

use crate::serverstate::ServerState;

#[get("/api/permissions", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions() -> Result<Vec<PermissionType>, anyhow::Error> {
    Ok(server_state.auth.permissions(authorization.token()).await?)
}

#[get("/api/permissions/roles", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_role_permissions() -> Result<Vec<RoleWithPermissions>, anyhow::Error> {
    Ok(server_state.auth.list_role_permissions(authorization.token()).await?)
}

#[post("/api/permissions/roles/update", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_set_role_permissions(role_with_permissions: RoleWithPermissions) -> Result<(), anyhow::Error> {
    Ok(server_state.auth.set_role_permissions(authorization.token(), role_with_permissions).await?)
}
