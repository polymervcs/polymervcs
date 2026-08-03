use std::path::PathBuf;

use crate::{db::{branch::Branch, onetomany::branchparents::Parent}, get_workspace_from_rw, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError};

use super::shouldupdatedb::open_and_update_db;

pub async fn switch<'a>(local_config: &LocalConfig, branch_name: &String, workspace_dir: &PathBuf) -> Result<(), PVCSError>{
    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let workspace = get_workspace_from_rw(&workspace_db_rw)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;

    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    let db_r = db.r_transaction()?;

    let Some(switch_branch) = Branch::get_from_full_branch_name(&db_r, &branch_name)? else {
        return Err(PVCSError::SwitchCommitError(format!("Branch {} not found", &branch_name)));
    };

    let parent = match &switch_branch.branch_id.get_latest_commit(&db_r)? {
        Some(latest_commit) => Parent::Commit(latest_commit.commit_id),
        None => Parent::Branch(switch_branch.branch_id.clone()),
    };

    let mut new_workspace = workspace.clone();
    new_workspace.working_parent = parent;

    workspace_db_rw.update(workspace, new_workspace)?;
    //reset_working_ancestries(&rw, &DateTime(jiff::Timestamp::now()))?;
    workspace_db_rw.commit()?;

    Ok(())
}
