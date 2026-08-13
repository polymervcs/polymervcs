use common::{auth::{newuser::NewUser, userwithroles::UserWithRoles}, db::user::UserId};
use dioxus::{fullstack::extract::Extension, prelude::*};

#[cfg(feature = "server")]
use dioxus::fullstack::{TypedHeader, headers::{Authorization, authorization::Bearer}};

use crate::serverstate::ServerState;

#[get("/api/users", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_users() -> Result<Vec<UserWithRoles>, anyhow::Error> {
    Ok(server_state.auth.list_users(authorization.token()).await?)
}

#[get("/api/users/roles", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_role_names() -> Result<Vec<String>, anyhow::Error> {
    Ok(server_state.auth.role_names(authorization.token()).await?)
}

#[post("/api/users/create", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_create_user(new_user: NewUser) -> Result<UserWithRoles, anyhow::Error> {
    Ok(server_state.auth.create_user(authorization.token(), new_user).await?)
}

#[post("/api/users/resend", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_resend_invite(user_id: UserId) -> Result<(), anyhow::Error> {
    Ok(server_state.auth.resend_invite(authorization.token(), user_id).await?)
}

#[post("/api/users/delete", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_delete_user(user_id: UserId) -> Result<(), anyhow::Error> {
    Ok(server_state.auth.delete_user(authorization.token(), user_id).await?)
}
