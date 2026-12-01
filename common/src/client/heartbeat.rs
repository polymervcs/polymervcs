use reqwest::Response;

use crate::{auth::validation::serverurl::ServerUrl, client::transport::{SendToServer, client}, REQUEST_TIMEOUT};


pub async fn heartbeat(server_url: &ServerUrl) -> Result<Response, anyhow::Error>{
    Ok(client()
        .get(server_url.extend(&["api", "v1", "heartbeat"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .send_to_server()
        .await?
        .error_for_status()?)
}