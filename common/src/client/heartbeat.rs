use reqwest::Response;

use crate::{auth::validation::serverurl::ServerUrl, REQUEST_TIMEOUT};


pub async fn heartbeat(server_url: &ServerUrl) -> Result<Response, anyhow::Error>{
    Ok(reqwest::Client::new()
        .get(server_url.extend(&["api", "v1", "heartbeat"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?
        .error_for_status()?)
}