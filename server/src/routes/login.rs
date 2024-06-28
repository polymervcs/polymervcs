use axum::{debug_handler, http::StatusCode, response::IntoResponse, routing::post, Form, Router};
use chrono::{TimeDelta, Utc};
use common::db::user::User;
use serde::{Deserialize, Serialize};

use crate::{auth::{backend::{AuthSession, Credentials}, usersession::UserSession}, error::Error};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session_key: u128
}

pub fn login_router() -> Router<()> {
    Router::new().route("/login", post(post_login))
}

#[debug_handler]
pub async fn post_login(
    mut auth_session: AuthSession,
    Form(creds): Form<Credentials>,
) -> impl IntoResponse {
    let user_password = match auth_session.authenticate(creds.clone()).await {
        Ok(Some(user_password)) => user_password,
        Ok(None) => return Error::WrongCredentialsError.into_response(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };

    if auth_session.login(&user_password).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    StatusCode::ACCEPTED.into_response()
}

pub fn generate(user: &User) -> UserSession {
    let now = Utc::now();

    UserSession {
        key: rand::random::<u128>(),
        expiration: now + TimeDelta::days(1),
        user_id: user.user_id,
    }
}