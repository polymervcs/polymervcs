use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{debug_handler, extract::{self, State}, http::StatusCode, routing::get, Extension, Json, Router};
use axum_extra::TypedHeader;
use common::db::user::User;
use headers::{Header, Connection};
use serde::{Deserialize, Serialize};

use crate::{auth::{backend::AuthSession}, error::Error, AppState};

#[debug_handler]
pub async fn create_workspace(State(state): State<AppState>, auth_session: AuthSession) -> Result<(), Error> {
    Ok(())   
}
