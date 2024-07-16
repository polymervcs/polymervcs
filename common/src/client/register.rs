use serde::{Deserialize, Serialize};
use url::Url;

use crate::{localconfig::cookiestore::cookie_store, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RegisterArgs {
    pub email: String,
    pub password: String,
}

pub async fn register(register_args: RegisterArgs, repo_url: &Url) -> Result<(), PVCSError> {
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;
    
    let register_url = repo_url.join("register").unwrap();

    println!("sending registration request");
    let res = client.post(register_url.as_str())
        .json(&register_args)
        .send()
        .await?;

    match res.error_for_status() {
        Ok(_) => {
            println!("registered sucessfully");
            Ok(())
        }
        ,
        Err(err) => Err(PVCSError::ReqwestError(err))
    }
}