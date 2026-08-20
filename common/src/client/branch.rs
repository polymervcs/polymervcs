use std::path::PathBuf;

use crate::{db::op::branch::BranchArgs, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}};

pub async fn branch<'a>(name: String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = local_config.get_session_access_token(&workspace.server_url)?;
    let _ = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    let extended_server_url = workspace.server_url.extend(&["branch"])?.extended_server_url;
    
    reqwest::Client::new()
        .post(extended_server_url)
        .bearer_auth(&bearer_token)
        .json(&BranchArgs {
            name: name.clone(),
            working_parent: workspace.working_parent.0.clone(),
            user_id: workspace.user_id,
        })
        .send().await?
        .error_for_status()?;

    let _ = download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    Ok(())
}