use std::path::PathBuf;

use crate::{db::{onetomany::branchparents::Parent, op::{get_branch, get_latest_commit, get_parent_branch}}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError};

use super::{downloaddb::download_db, shouldupdatedb::should_update_db};

pub async fn switch<'a>(local_config: &LocalConfig, branch_name: &String, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError>{
    let db = open_db(db_path)?;
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;

    let db = if should_update_db(&workspace.repository_url, &bearer_token, &db).await? {
        download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        db
    };
    let db_r = db.r_transaction()?;

    let Some(switch_branch) = get_branch(&db_r, &branch_name)? else {
        return Err(PVCSError::SwitchError(format!("Branch {} not found", &branch_name)));
    };

    let parent = match get_latest_commit(&db_r, &switch_branch.branch_id)? {
        Some(latest_commit) => Some(Parent::Commit(latest_commit.commit_id)),
        None => match get_parent_branch(&db_r, &switch_branch)? {
            Some(parent_branch) => Some(Parent::Branch(parent_branch.branch_id)),
            None => None,
        }
    };

    let mut new_workspace = workspace.clone();
    new_workspace.working_parent = parent;
    new_workspace.working_branch_id = switch_branch.branch_id;

    let rw = workspace_db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    //reset_working_ancestries(&rw, &DateTime(chrono::Utc::now()))?;
    rw.commit()?;

    Ok(())
}
