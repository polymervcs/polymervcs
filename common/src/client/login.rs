use serde::{Deserialize, Serialize};
use url::Url;

use crate::{localconfig::cookiestore::cookie_store, vcerror::VCError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

pub async fn login(login_args: LoginArgs, repo_url: &Url) -> Result<(), VCError> {
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;
    
    let login_url = repo_url.join("login").unwrap();
    let res = client.post(login_url)
        .json(&login_args)
        .send()
        .await?;

    match res.error_for_status() {
        Ok(_) => Ok(()),
        Err(err) => Err(VCError::ReqwestError(err))
    }
}