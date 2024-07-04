use url::Url;

use crate::{localconfig::cookiestore::{cookie_store, save_cookies}, vcerror::VCError};

pub async fn logout(repo_url: &Url) -> Result<(), VCError> {
    let cookie_store = cookie_store();
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store.clone())
        .build()?;
    
    let logout_url = repo_url.join("logout").unwrap();
    let res = client.get(logout_url)
        .send()
        .await?;

    save_cookies(&cookie_store.lock().unwrap());

    println!("{}", &res.status());

    match res.error_for_status() {
        Ok(res) => Ok(()),
        Err(err) => Err(VCError::ReqwestError(err))
    }
}