use url::Url;

use crate::{client::createworkspace::extend_repo_url, db::datetime::DateTime, pvcserror::PVCSError};

pub async fn last_updated(server_url: &Url, bearer_token: &String) -> Result<DateTime, PVCSError> {
    Ok(reqwest::Client::new()
        .get(extend_repo_url(server_url, &["last-updated"]))
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json().await?
    )
}