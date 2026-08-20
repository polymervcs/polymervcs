use std::collections::{HashMap, HashSet};

#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{permission::PermissionType, role::RoleId}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerState;

#[get("/api/v1/permissions/?user_id", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions_for_user(user_id: UserId,) -> Result<HashSet<PermissionType>, anyhow::Error> {
    Ok(server_state.auth.get_permissions_for_user(authorization.token(), user_id).await?)
}

#[get("/api/v1/permissions/user", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions_for_all_users() -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error> {
    Ok(server_state.auth.get_permissions_for_all_users(authorization.token()).await?)
}

#[get("/api/v1/permissions/roles", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions_for_all_roles() -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error> {
    Ok(server_state.auth.get_permissions_for_all_roles(authorization.token()).await?)
}
