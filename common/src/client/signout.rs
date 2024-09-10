use url::Url;

use crate::{localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signout(local_config: &mut LocalConfig, repo_url: &Url) -> Result<(), PVCSError> {   
    
    let bearer_token = local_config.get_session_access_token(&repo_url)?;
    
    reqwest::Client::new()
        .get(repo_url.join("singout").unwrap())
        .bearer_auth(&bearer_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?;

    local_config.sessions.remove(&repo_url);
    local_config.write(&LocalConfig::path())?;

    Ok(())
}