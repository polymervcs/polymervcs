use std::collections::{HashMap, HashSet};

#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{permission::PermissionType, role::{Role, RoleId}}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/roles", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_all_roles() -> Result<HashMap<RoleId, Role>, anyhow::Error> {
    Ok(auth.get_all_roles(authorization.token()).await?)
}

#[get("/api/v1/roles/user", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_roles_for_all_users() -> Result<HashMap<UserId, Role>, anyhow::Error> {
    Ok(auth.get_roles_for_all_users(authorization.token()).await?)
}

#[get("/api/v1/roles/?permission_types", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>,)]
pub(crate) async fn get_roles_for_permission_types(permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error> {
    Ok(auth.get_roles_for_permission_types(authorization.token(), permission_types).await?)
}

#[patch("/api/v1/roles/?role_id&permission_types", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn patch_role_permissions(role_id: RoleId, permission_types: HashSet<PermissionType>) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error> {
    Ok(auth.set_role_permissions(authorization.token(), role_id, permission_types).await?)
}

#[put("/api/v1/roles/?name", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn put_create_role(name: String) -> Result<Role, anyhow::Error> {
    Ok(auth.create_role(authorization.token(), &name).await?)
}

#[patch("/api/v1/roles/name?role_id&name", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn patch_role_name(role_id: RoleId, name: String) -> Result<Role, anyhow::Error> {
    Ok(auth.rename_role(authorization.token(), role_id, name).await?)
}

#[delete("/api/v1/roles/{role_id}", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn delete_role(role_id: RoleId) -> Result<(), anyhow::Error> {
    Ok(auth.delete_role(authorization.token(), role_id).await?)
}