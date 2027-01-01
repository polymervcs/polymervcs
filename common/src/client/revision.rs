use crate::{auth::validation::serverurl::ServerUrl, client::{ServerErrorMessage, transport::{SendToServer, client}}, REQUEST_TIMEOUT};

pub async fn revision(server_url: &ServerUrl, bearer_token: &String) -> Result<u64, anyhow::Error> {
    Ok(client()
        .get(server_url.extend(&["api", "v1", "revision"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(bearer_token)
        .send_to_server().await?
        .error_for_status_with_message().await?
        .json().await?
    )
}