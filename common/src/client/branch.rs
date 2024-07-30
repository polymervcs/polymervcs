use std::path::PathBuf;

use native_db::Builder;

use crate::{db::op::branch::BranchArgs, localconfig::cookiestore::cookie_store, pvcserror::PVCSError, workspace::{op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn branch<'a>(name: String, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    };
            
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;

    if should_update_db(&workspace_db, &db_path).await? {
        let _ = download_db(&client, &workspace.repository_url, &db_path, &blobs_dir).await?;
    }

    let res = client.post(workspace.repository_url.join("branch").unwrap())
        .json(&BranchArgs {
            name: name.clone(),
            working_branch_id: workspace.working_branch_id.clone(),
            working_parent: workspace.working_parent.clone()
        }).send()
        .await?
        .error_for_status();
    
    if let Err(err) = res {
        return Err(PVCSError::ReqwestError(err));  
    };

    let _ = download_db(&client, &workspace.repository_url, &db_path, &blobs_dir).await?;
    Ok(())
}