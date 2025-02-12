use std::path::PathBuf;

use crate::{get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError};

pub async fn signout<'a>(local_config: &mut LocalConfig, workspace_db_path: &PathBuf) -> Result<(), PVCSError> {   
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    
    reqwest::Client::new()
        .get(workspace.repository_url.join("api/v1/signout")?)
        .bearer_auth(&local_config.get_session_access_token(&workspace.user_id)?)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?;

    local_config.sessions.remove(&workspace.user_id);
    local_config.servers.remove(&workspace.user_id);
    local_config.singed_in_state = None;
    local_config.write(&LocalConfig::path())?;

    Ok(())
}
