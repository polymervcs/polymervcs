use axum::{debug_handler, extract::Json, http::StatusCode, routing::post, Router};
use common::{auth::{session::Session, supabasesession::SupabaseSession, user::EmailAndPassword}, pvcserror::PVCSError};
use serde::{Deserialize, Serialize};

use crate::AppState;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct SigninResponse {
    pub session_key: u128
}

pub fn signin_router(_: AppState) -> Router<> {
    Router::new().route("/signin", post(post_signin))
}

#[debug_handler]
async fn post_signin(Json(email_and_password): Json<EmailAndPassword>) -> Result<Json<Session>, PVCSError> {
    let session = reqwest::Client::new()
        .post("https://polymervcs.com/api/v1/signin")
        .json(&email_and_password)
        .send()
        .await?
        .error_for_status().map_err(|err| {
            if err.status() == Some(StatusCode::BAD_REQUEST) {
                PVCSError::UserCredentialsError
            } else {
                PVCSError::ReqwestError(err)
            }
        })?
        .json::<SupabaseSession>().await?.into();

    Ok(Json(session))
}
