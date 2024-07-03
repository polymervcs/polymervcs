use serde::{Deserialize, Serialize};
use url::Url;

use crate::{localconfig::cookiestore::{cookie_store, save_cookies}, vcerror::VCError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

pub async fn login(login_args: LoginArgs, repo_url: &Url) -> Result<(), VCError> {
    let cookie_store = cookie_store();
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store.clone())
        .build()?;
    
    let login_url = repo_url.join("login").unwrap();
    let res = client.post(login_url)
        .json(&login_args)
        .send()
        .await?;

    save_cookies(&cookie_store.lock().unwrap());

    println!("{}", &res.status());

    match res.error_for_status() {
        Ok(res) => Ok(()),
        Err(err) => Err(VCError::ReqwestError(err))
    }
}