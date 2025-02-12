use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, op::get_full_branch_name, repository::RepositoryId, MODELS}, db_path, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::should_update_db}, WorkspaceDB, PVCSDB};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<Branch>, PVCSError> {
    let db = open_db(db_path)?;
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = if should_update_db(&workspace.repository_url, &bearer_token, &db).await? {
        download_db(&workspace.repository_url, &bearer_token, &db_path, blobs_dir).await?
    } else {
        db
    };
    Ok(db.r_transaction()?.scan().primary::<Branch>()?.all()?
        .filter_map(|b| b.ok())
        .collect()
    )
}

pub async fn find_branches_names<'a>(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let branches = find_branches(local_config, db_path, workspace_db_path, blobs_dir).await?;
    let db = open_db(db_path)?;
    let r = db.r_transaction()?;
    Ok(branches
        .into_iter()
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect())

}