use std::path::PathBuf;

use native_db::Builder;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, op::get_full_branch_name, repository::RepositoryId, MODELS}, localconfig::localconfig::LocalConfig, open_workspace, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::should_update_db}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(db_path: &PathBuf,) -> Result<Vec<Branch>, PVCSError> { //workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    // let (workspace_db, workspace) = open_workspace(&workspace_db_path)?;
    // let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;

    // if should_update_db(&workspace.repository_url, &bearer_token, &workspace_db, &db_path).await? {
    //     let _ = download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?;
    // }

    let db = Builder::new().open(&MODELS, db_path)?;
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Branch>()?.all()?
        .filter_map(|b| b.ok())
        .collect()
    )
}

pub async fn find_branches_names<'a>(db_path: &PathBuf,) -> Result<Vec<String>, PVCSError> {
    let branches = find_branches(&db_path).await?;
    let db = Builder::new().open(&MODELS, db_path)?;
    let r = db.r_transaction()?;
    Ok(branches
        .into_iter()
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect())
}