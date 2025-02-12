use std::path::PathBuf;

use crate::{db::{commit::Commit, op::print_commit}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::should_update_db}};

pub async fn find_commits<'a>(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let db = open_db(db_path)?;
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = if should_update_db(&workspace.repository_url, &bearer_token, &db).await? {
        download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        db
    };
 
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Commit>()?.all()?
        .filter_map(|b| b.ok())
        .map(|c| print_commit(&r, &c.commit_id).unwrap())
        .collect()
    )
}