use chrono::{DateTime, Utc};
use url::Url;

use crate::{localconfig::cookiestore::cookie_store, vcerror::VCError};

pub async fn last_updated<'a>(repo_url: &Url) -> Result<DateTime<Utc>, VCError> {
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;

    let res = client.get(repo_url.join("last-updated/").unwrap())
        .send()
        .await?
        .error_for_status();

    match res {
        Ok(res) => Ok(res.json::<DateTime<Utc>>().await?),    
        Err(err) => Err(VCError::ReqwestError(err)),
    }
}