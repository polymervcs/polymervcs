use chrono::{DateTime, Utc};
use url::Url;

use crate::pvcserror::PVCSError;

pub async fn last_updated<'a>(repo_url: &Url) -> Result<DateTime<Utc>, PVCSError> {
    let client = reqwest::Client::builder().build()?;

    let last_updated_url = repo_url.join("last-updated").unwrap();
    let res = client.get(last_updated_url)
        .send()
        .await?
        .error_for_status();

    match res {
        Ok(res) => Ok(res.json::<DateTime<Utc>>().await?),    
        Err(err) => Err(PVCSError::ReqwestError(err)),
    }
}