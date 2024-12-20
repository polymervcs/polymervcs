use std::path::PathBuf;

use native_db::Builder;

use crate::{localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn signout(local_config: &mut LocalConfig, workspace_db_path: &PathBuf) -> Result<(), PVCSError> {   
    let Ok(workspace_db) = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path) else {
        return Err(PVCSError::RepositoryError("Active workspace does not exist".to_owned()));
    };            

    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::RepositoryError("Active workspace does not exist".to_owned()));
    };
        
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
