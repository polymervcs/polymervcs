use common::{auth::{session::Session, supabasesession::SupabaseSession, user::{EmailAndPassword, User}}, pvcserror::PVCSError};
use reqwest::{Error, StatusCode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
struct RefreshToken {
    pub refresh_token: String,
}

const BASE_URL: &str = "https://polymervcs.com/api/v1/";

pub async fn signin(email_and_password: &EmailAndPassword) -> Result<Session, PVCSError> {
    Ok(reqwest::Client::new()
        .post(BASE_URL.to_owned() + "signin")
        .json(&email_and_password)
        .send().await?
        .error_for_status().map_err(map_credentials_error)?
        .json::<SupabaseSession>().await?.into())
}

pub async fn get_user(bearer_token: &str) -> Result<User, PVCSError> {
    Ok(reqwest::Client::new()
        .get(BASE_URL.to_owned() + "user")
        .bearer_auth(&bearer_token)
        .send().await?
        .error_for_status().map_err(map_credentials_error)?
        .json::<User>().await?)
}

fn map_credentials_error(err: Error) -> PVCSError {
    if err.status() == Some(StatusCode::BAD_REQUEST) {
        PVCSError::UserCredentialsError
    } else {
        PVCSError::ReqwestError(err)
    }
}
