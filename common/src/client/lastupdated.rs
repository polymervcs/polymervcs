use chrono::{DateTime, Utc};
use url::Url;

use crate::pvcserror::PVCSError;

pub async fn last_updated(server_url: &Url, bearer_token: &String) -> Result<DateTime<Utc>, PVCSError> {
    let url = server_url.join("last-updated").unwrap();
    Ok(reqwest::Client::new()
        .get(url)
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json().await?
    )
}