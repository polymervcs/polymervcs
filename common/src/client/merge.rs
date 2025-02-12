use std::path::PathBuf;

use crate::{db::{self, op::get_latest_commit}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::{activemerge::ActiveMerge, op::{downloaddb::download_db, shouldupdatedb::should_update_db}}};

pub async fn merge<'a>(local_config: &LocalConfig, from_branch_name: &String, db_path: &PathBuf,  workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    let db = open_db(db_path)?;
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    if workspace.active_merge.is_some() {
        return Err(PVCSError::MergeError("Merge already in progress".to_owned()));
    };
    
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = if should_update_db(&workspace.repository_url, &bearer_token, &db).await? {
        download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        db
    };

    let r = db.r_transaction()?;

    let Some(latest_workspace_commit) = get_latest_commit(&r, &workspace.working_branch_id)? else {
        return Err(PVCSError::MergeError("Branch does not exist".to_owned()));
    };

    // TODO: support merging from arbitrary commits
    let conflicts = db::op::merge::merge(&r, &latest_workspace_commit.commit_id, &from_branch_name)?;

    let mut new_workspace = workspace.clone();
    new_workspace.active_merge = Some(ActiveMerge {
        commit_id: latest_workspace_commit.commit_id,
        conflicts 
    });
    let workspace_rw = workspace_db.rw_transaction()?;
    workspace_rw.update(workspace, new_workspace)?;
    workspace_rw.commit()?;

    Ok(())
}