use crate::{auth::validation::serverurl::ServerUrl, REQUEST_TIMEOUT};

pub async fn last_updated(server_url: &ServerUrl, bearer_token: &String) -> Result<jiff::Timestamp, anyhow::Error> {
    Ok(reqwest::Client::new()
        .get(server_url.extend(&["api", "v1", "last-updated"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status()?
        .json().await?
    )
}