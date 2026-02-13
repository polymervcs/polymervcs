use std::path::PathBuf;

use crate::{client::createworkspace::extend_repo_url, db::op::branch::BranchArgs, get_workspace_from_rw, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}};

pub async fn branch<'a>(local_config: &LocalConfig, name: String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {    
    let workspace_db= open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let workspace = get_workspace_from_rw(&workspace_db_rw)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let _ = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;

    reqwest::Client::new()
        .post(extend_repo_url(&workspace.repository_url, &["branch"]))
        .bearer_auth(&bearer_token)
        .json(&BranchArgs {
            name: name.clone(),
            working_parent: workspace.working_parent.clone(),
            user_id: workspace.user_id,
        })
        .send().await?
        .error_for_status()?;

    let _ = download_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    Ok(())
}