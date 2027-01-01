#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{auth::{createdservicetoken::CreatedServiceToken, servicetoken::{ServiceToken, ServiceTokenId}}, db::user::UserId};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;
use jiff::Timestamp;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

#[get("/api/v1/servicetokens", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_all_service_tokens() -> Result<Vec<ServiceToken>, anyhow::Error> {
    auth.get_all_service_tokens(&bearer).await
}

#[post("/api/v1/servicetokens", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_service_token(service_user_id: UserId, name: String, expires_at: Option<Timestamp>) -> Result<CreatedServiceToken, anyhow::Error> {
    auth.create_service_token(&bearer, service_user_id, name, expires_at).await
}

#[delete("/api/v1/servicetokens/{service_token_id}", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn delete_service_token(service_token_id: ServiceTokenId) -> Result<(), anyhow::Error> {
    auth.revoke_service_token(&bearer, service_token_id).await
}
