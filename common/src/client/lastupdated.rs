use url::Url;

use crate::{db::meta::lastupdated::LastUpdated, localconfig::cookiestore::cookie_store, vcerror::VCError, workspace::workspace::{Workspace, WorkspaceId}};

pub async fn last_updated<'a>(repo_url: &Url) -> Result<LastUpdated, VCError> {
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;

    let res = client.get(repo_url.join("last-updated/").unwrap())
        .send()
        .await?
        .error_for_status();

    match res {
        Ok(res) => Ok(res.json::<LastUpdated>().await?),    
        Err(err) => Err(VCError::ReqwestError(err)),
    }
}