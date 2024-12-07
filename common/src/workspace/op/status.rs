use std::path::PathBuf;

use native_db::Builder;

use crate::{db::{branch::Branch, MODELS}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::{manytomany::workingancestries::WorkingAncestries, op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn status(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    let Ok(workspace_db) = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path) else {
        return Err(PVCSError::RepositoryError("Active workspace does not exist".to_owned()));
    };            

    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::RepositoryError("Active workspace does not exist".to_owned()));
    };
    
    let bearer_token = local_config.get_session_access_token(&workspace.repository)?;
    let server_url = &workspace.repository.get_server_url(&bearer_token).await?;

    let db = if should_update_db(&server_url, &bearer_token, &workspace_db, &db_path).await? {
        download_db(&server_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        Builder::new().open(&MODELS, db_path)?
    };
    
    let branch_name = match db.r_transaction()?.get().primary::<Branch>(&workspace.working_branch_id)? {
        Some(branch) => branch.name,
        None => "(none)".to_owned(),
    };

    println!("workspace: {}", workspace.name);
    println!("branch: {}", branch_name);

    let mut files = workspace_db.r_transaction()?.scan().primary::<WorkingAncestries>()?.all()?
        .filter_map(|w| w.ok())
        .map(|w| w.path)
        .collect::<Vec<_>>();
    files.sort();

    if files.len() > 0 {
        for file in files {
            println!("\t{}", file);
        }
    } else {
        println!("\nNo changes detected");
    }
    

    Ok(())
}