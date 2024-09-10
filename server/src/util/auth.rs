use axum_extra::headers::authorization::Bearer;
use common::{auth::{session::Session, supabasesession::SupabaseSession, user::User}, pvcserror::PVCSError};
use reqwest::{header::{HeaderMap, HeaderValue}, StatusCode};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Serialize, Deserialize, Clone)]
struct EmailAndPassword {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct RefreshToken {
    pub refresh_token: String,
}

#[derive(Debug, Clone)]
pub struct Auth {
    url: Url,
    pub api_key: String,
    headers: HeaderMap,
}

impl Auth {
    pub fn new(url: Url, api_key: String) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert("apikey", HeaderValue::from_str(&api_key).expect("could not parse api key into header"));

        Self {
            url: url.join("auth/v1/").expect("could not parse supabase url"),
            api_key,
            headers,
        }
    }

    pub async fn get_user(&self, bearer: &Bearer) -> Result<User, PVCSError> {
        let url = self.url.join("user").unwrap();
        let response = reqwest::Client::new()
            .get(url)
            .headers(self.headers.clone())
            .bearer_auth(bearer.token())
            .send()
            .await?
            .error_for_status()?        
            .json::<User>()
            .await;

        match response {
            Ok(user) => Ok(user),
            Err(err) => Err(PVCSError::ReqwestError(err))
        }
    }

    pub async fn signup(&self, email: &String, password: &String) -> Result<User, PVCSError> {
        let url = self.url.join("signup").unwrap();
        let body = EmailAndPassword {
            email: email.clone(),
            password: password.clone(),
        };

        let response = reqwest::Client::new()
            .post(url)
            .headers(self.headers.clone())
            .json(&body)
            .send()
            .await?
            .error_for_status()?        
            .json::<User>()
            .await;

        match response {
            Ok(user) => Ok(user),
            Err(err) => Err(PVCSError::ReqwestError(err))
        }
    }

    pub async fn signin(&self, email: &String, password: &String) -> Result<Session, PVCSError> {
        let url = self.url.join("token").unwrap();
        let body = EmailAndPassword {
            email: email.clone(),
            password: password.clone(),
        };

        let response = reqwest::Client::new()
            .post(url)
            .headers(self.headers.clone())
            .json(&body)
            .query(&[("grant_type", "password")])
            .send()
            .await?;

        match response.error_for_status() {
            Ok(response) => Ok(response.json::<SupabaseSession>().await?.into()),
            Err(err) => {
                if err.status() == Some(StatusCode::BAD_REQUEST) {
                    Err(PVCSError::UserPasswordError)
                } else {
                    Err(PVCSError::ReqwestError(err))
                }
            }
        }
    }

    pub async fn refresh(&self, refresh_token: String) -> Result<Session, PVCSError> {
        let url = self.url.join("token").unwrap();
        let body = RefreshToken { refresh_token };
        
        let response = reqwest::Client::new()
            .post(url)
            .headers(self.headers.clone())
            .json(&body)
            .query(&[("grant_type", "refresh_token")])
            .send()
            .await?
            .error_for_status()?        
            .json::<SupabaseSession>()
            .await;

        match response {
            Ok(session) => Ok(session.into()),
            Err(err) => Err(PVCSError::ReqwestError(err))
        }
    }
}