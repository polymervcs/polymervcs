use std::path::PathBuf;

use crate::{db::commit::Commit, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

pub async fn find_commits<'a>(local_config: &LocalConfig, workspace_dir: &PathBuf) -> Result<Vec<Commit>, PVCSError> {
    let (workspace_db, _workspace_lock) = open_workspace_db(workspace_dir)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
 
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Commit>()?.all()?
        .filter_map(|b| b.ok())
        .collect()
    )
}