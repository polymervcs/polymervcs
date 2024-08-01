use axum::{debug_handler, extract::Json, http::StatusCode, response::IntoResponse, routing::post, Router};
use common::{db::user::User, pvcserror::PVCSError};
use serde::{Deserialize, Serialize};

use crate::auth::{self, backend::{AuthCredentials, AuthSession}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session_key: u128
}

pub fn login_router() -> Router<()> {
    Router::new().route("/login", post(post_login))
}

#[debug_handler]
async fn post_login(mut auth_session: AuthSession, Json(creds): Json<AuthCredentials>) -> Result<impl IntoResponse, PVCSError> {
    let user_password = match auth_session.authenticate(creds.clone()).await {
        Ok(Some(user_password)) => user_password,
        Ok(None) => {
            return Err(PVCSError::UserCredentialsError);
        },
        Err(_) => {
            return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    };

    if auth_session.login(&user_password).await.is_err() {
        return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    let Some(user) = User::get(&auth_session.backend.db.0, &creds.email)? else {
        return Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    
    Ok(Json(user).into_response())
}
