use std::path::PathBuf;

use native_db::Builder;

use crate::{db::op::branch::BranchArgs, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::{op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn branch<'a>(local_config: &LocalConfig, name: String, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {    
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    };

    let bearer_token = local_config.get_session_access_token(&workspace.repository)?;  
    let server_url = &workspace.repository.get_server_url(&bearer_token).await?;

    if should_update_db(&workspace.repository, &bearer_token, &workspace_db, &db_path).await? {
        let _ = download_db(&server_url, &bearer_token, &db_path, &blobs_dir).await?;
    }

    let token = local_config.get_last_session_access_token()?;
    let branch_url = workspace.repository.get_server_url(&token).await?.join("branch")?;
    reqwest::Client::new()
        .post(branch_url)
        .bearer_auth(token)
        .json(&BranchArgs {
            name: name.clone(),
            working_branch_id: workspace.working_branch_id.clone(),
            working_parent: workspace.working_parent.clone()
        })
        .send().await?
        .error_for_status()?;

    let _ = download_db(&server_url, &bearer_token, &db_path, &blobs_dir).await?;
    Ok(())
}