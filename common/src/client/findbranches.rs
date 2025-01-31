use std::path::PathBuf;

use native_db::Builder;
use serde::{Deserialize, Serialize};

use crate::{db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, op::get_full_branch_name, repository::{Repository, RepositoryId}, MODELS}, localconfig::localconfig::LocalConfig, open_db, pvcserror::PVCSError, workspace::{op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    // let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    // let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
    //     return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    // };

    // let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;

    // if should_update_db(&workspace.repository_url, &bearer_token, &workspace_db, &db_path).await? {
    //     let _ = download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?;
    // }

    let db = open_db(&db_path)?;  //Builder::new().open(&MODELS, db_path)?;
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Branch>()?.all()?
        .filter_map(|b| b.ok())
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect()
    )
}