use axum::{debug_handler, extract::{Json, State}, http::StatusCode, response::IntoResponse, routing::post, Router};
use serde::{Deserialize, Serialize};

use crate::{auth::backend::{AuthCredentials, AuthSession}, error::Error, AppState};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session_key: u128
}

pub fn login_router() -> Router<AppState> {
    Router::new().route("/login", post(post_login))
}

#[debug_handler]
async fn post_login(State(_): State<AppState>, mut auth_session: AuthSession, Json(creds): Json<AuthCredentials>) -> impl IntoResponse {
    let user_password = match auth_session.authenticate(creds.clone()).await {
        Ok(Some(user_password)) => user_password,
        Ok(None) => {
            return Error::WrongCredentialsError.into_response();
        },
        Err(_) => {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    if auth_session.login(&user_password).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    StatusCode::ACCEPTED.into_response()
}
