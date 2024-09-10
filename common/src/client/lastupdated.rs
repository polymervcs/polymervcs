use chrono::{DateTime, Utc};
use url::Url;

use crate::pvcserror::PVCSError;

pub async fn last_updated<'a>(repo_url: &Url, bearer_token: &String) -> Result<DateTime<Utc>, PVCSError> {
    Ok(reqwest::Client::new()
        .get(repo_url.join("last-updated").unwrap())
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json().await?
    )
}