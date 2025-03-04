use relative_path::RelativePathBuf;

use crate::{db::op::branch::BranchArgs, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}};

pub async fn branch<'a>(local_config: &LocalConfig, name: String, db_path: &RelativePathBuf, workspace_db_path: &RelativePathBuf, blobs_dir: &RelativePathBuf) -> Result<(), PVCSError> {    
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let _ = open_and_update_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?;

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