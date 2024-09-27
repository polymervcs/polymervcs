use std::path::PathBuf;

use native_db::Builder;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, op::get_full_branch_name, repository::RepositoryId, MODELS}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::{op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    };

    let bearer_token = local_config.get_session_access_token(&workspace.repository)?;
    let server_url = &workspace.repository.get_server_url(&bearer_token).await?;

    if should_update_db(&workspace.repository, &bearer_token, &workspace_db, &db_path).await? {
        let _ = download_db(&server_url, &bearer_token, &db_path, &blobs_dir).await?;
    }

    let db = Builder::new().open(&MODELS, db_path)?;   
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Branch>()?.all()
        .filter_map(|b| b.ok())
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect()
    )
}