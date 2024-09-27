use url::Url;

use crate::{localconfig::{localconfig::LocalConfig, repotype::RepoType}, pvcserror::PVCSError};

pub async fn signout(local_config: &mut LocalConfig, server_url: &Url) -> Result<(), PVCSError> {   
    
    let repo = RepoType::from_url(server_url)?;
    let token = local_config.get_session_access_token(&repo)?;
    let signout_url = repo.get_server_url(&token).await?.join("signout")?;

    reqwest::Client::new()
        .get(signout_url)
        .bearer_auth(&token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?;

    local_config.sessions.remove(&repo);
    local_config.write(&LocalConfig::path())?;

    Ok(())
}
