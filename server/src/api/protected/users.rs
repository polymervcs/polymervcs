#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{invite::Invite, role::{Role, RoleId}, user::User, userprofile::UserProfile}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/users", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_all_users() -> Result<Vec<User>, anyhow::Error> {
    Ok(auth.get_all_users(&bearer).await?)
}

#[get("/api/v1/users/me", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_own_profile() -> Result<UserProfile, anyhow::Error> {
    Ok(auth.get_own_profile(&bearer).await?)
}

#[put("/api/v1/users", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn put_create_user(email: String, role_id: RoleId) -> Result<Invite, anyhow::Error> {
    Ok(auth.create_user(&bearer, email, role_id).await?)
}

#[delete("/api/v1/users/{user_id}", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn delete_user(user_id: UserId) -> Result<(), anyhow::Error> {
    Ok(auth.delete_user(&bearer, user_id).await?)
}

#[patch("/api/v1/users/role?user_id&role_id", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn patch_user_role(user_id: UserId, role_id: RoleId) -> Result<Role, anyhow::Error> {
    Ok(auth.set_user_role(&bearer, user_id, role_id).await?)
}
