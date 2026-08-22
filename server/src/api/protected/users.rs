#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{role::RoleId, user::User}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/users", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_all_users() -> Result<Vec<User>, anyhow::Error> {
    Ok(auth.get_all_users(authorization.token()).await?)
}

#[put("/api/v1/users", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn put_create_user(email: String, role_id: RoleId) -> Result<User, anyhow::Error> {
    Ok(auth.create_user(authorization.token(), email, role_id).await?)
}

#[delete("/api/v1/users/{user_id}", Extension(auth): Extension<ServerAuth>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn delete_user(user_id: UserId) -> Result<(), anyhow::Error> {
    Ok(auth.delete_user(authorization.token(), user_id).await?)
}
