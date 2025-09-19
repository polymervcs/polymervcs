use reqwest::Response;
use url::Url;

use crate::pvcserror::PVCSError;

pub async fn heartbeat(repository_url: &Url) -> Result<Response, PVCSError>{
    let mut heartbeat_url  = repository_url.clone();
    heartbeat_url.path_segments_mut().unwrap().pop_if_empty().extend(&["heartbeat"]);

    Ok(reqwest::Client::new()
        .get(heartbeat_url)
        .send()
        .await?
        .error_for_status()?)
}