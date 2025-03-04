use relative_path::RelativePathBuf;

use crate::{db::commit::Commit, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

pub async fn find_commits<'a>(local_config: &LocalConfig, db_path: &RelativePathBuf, workspace_db_path: &RelativePathBuf, blobs_dir: &RelativePathBuf) -> Result<Vec<String>, PVCSError> {
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, db_path, blobs_dir).await?;
 
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Commit>()?.all()?
        .filter_map(|b| b.ok())
        .map(|commit| format!("{}/{}", commit.commit_id.0.to_string(), commit.message))
        .collect()
    )
}