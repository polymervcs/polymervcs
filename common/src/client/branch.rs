use std::path::PathBuf;

use crate::{db::op::branch::BranchArgs, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::should_update_db}};

pub async fn branch<'a>(local_config: &LocalConfig, name: String, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {    
    let db = open_db(db_path)?;
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    if should_update_db(&workspace.repository_url, &bearer_token, &db).await? {
        download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?;
    }

    reqwest::Client::new()
        .post( workspace.repository_url.join("branch")?)
        .bearer_auth(&bearer_token)
        .json(&BranchArgs {
            name: name.clone(),
            working_branch_id: workspace.working_branch_id.clone(),
            working_parent: workspace.working_parent.clone()
        })
        .send().await?
        .error_for_status()?;

    let _ = download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?;
    Ok(())
}