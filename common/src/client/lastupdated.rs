use chrono::{DateTime, Utc};

use crate::{localconfig::repotype::RepoType, pvcserror::PVCSError};

pub async fn last_updated<'a>(repo: &RepoType, bearer_token: &String) -> Result<DateTime<Utc>, PVCSError> {
    let url = repo.get_url().join("last-updated").unwrap();
    Ok(reqwest::Client::new()
        .get(url)
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json().await?
    )
}