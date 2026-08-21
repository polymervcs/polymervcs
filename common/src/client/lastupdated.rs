use crate::{auth::validation::serverurl::ServerUrl, pvcserror::PVCSError};

pub async fn last_updated(server_url: &ServerUrl, bearer_token: &String) -> Result<jiff::Timestamp, PVCSError> {
    Ok(reqwest::Client::new()
        .get(server_url.extend(&["api", "v1", "last-updated"])?.extended_server_url)
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json().await?
    )
}