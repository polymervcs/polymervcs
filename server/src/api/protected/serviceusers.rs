#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{role::RoleId, serviceuser::ServiceUser}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/serviceusers", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_all_service_users() -> Result<Vec<ServiceUser>, anyhow::Error> {
    auth.get_all_service_users(&bearer).await
}

#[post("/api/v1/serviceusers", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_service_user(name: String, role_id: RoleId) -> Result<ServiceUser, anyhow::Error> {
    auth.create_service_user(&bearer, name, role_id).await
}

#[patch("/api/v1/serviceusers/role", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn patch_service_user_role(service_user_id: UserId, role_id: RoleId) -> Result<ServiceUser, anyhow::Error> {
    auth.set_service_user_role(&bearer, service_user_id, role_id).await
}

#[delete("/api/v1/serviceusers/{service_user_id}", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn delete_service_user(service_user_id: UserId) -> Result<(), anyhow::Error> {
    auth.delete_service_user(&bearer, service_user_id).await
}
