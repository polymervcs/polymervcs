use std::path::PathBuf;

use native_db::Builder;

use crate::{db::{commit::Commit, op::print_commit, MODELS}, localconfig::localconfig::LocalConfig, open_workspace, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::should_update_db}};

pub async fn find_commits<'a>(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let (workspace_db, workspace) = open_workspace(workspace_db_path)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;

    if should_update_db(&workspace.repository_url, &bearer_token, &workspace_db, &db_path).await? {
        let _ = download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?;
    }

    let db = Builder::new().open(&MODELS, db_path)?;   
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Commit>()?.all()?
        .filter_map(|b| b.ok())
        .map(|c| print_commit(&r, &c.commit_id).unwrap())
        .collect()
    )
}