use axum::{debug_handler, extract::State, http::StatusCode, response::IntoResponse, routing::get, Router};
use serde::{Deserialize, Serialize};

use crate::{auth::backend::AuthSession, AppState};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session_key: u128
}

pub fn logout_router() -> Router<AppState> {
    Router::new().route("/logout", get(get_logout))
}

#[debug_handler]
async fn get_logout(State(_): State<AppState>, mut auth_session: AuthSession) -> impl IntoResponse {
    match auth_session.logout().await {
        Ok(_) => StatusCode::ACCEPTED.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
