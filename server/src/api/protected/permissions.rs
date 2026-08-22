use std::collections::{HashMap, HashSet};

#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{permission::PermissionType, role::RoleId}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/permissions/?user_id", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions_for_user(user_id: UserId,) -> Result<HashSet<PermissionType>, anyhow::Error> {
    Ok(auth.get_permissions_for_user(authorization.token(), user_id).await?)
}

#[get("/api/v1/permissions/user", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions_for_all_users() -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error> {
    Ok(auth.get_permissions_for_all_users(authorization.token()).await?)
}

#[get("/api/v1/permissions/roles", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_permissions_for_all_roles() -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error> {
    Ok(auth.get_permissions_for_all_roles(authorization.token()).await?)
}
