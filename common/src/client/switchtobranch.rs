use std::path::PathBuf;

use crate::{db::branch::{Branch, BranchId}, get_workspace_from_rw, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::PendingFile, op::shouldupdatedb::open_and_update_db}};

pub async fn switch_to_branch(local_config: &mut LocalConfig, workspace_dir: &PathBuf, branch_id: &BranchId) -> Result<(), PVCSError> {
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::SwitchBranchError("You do not appear to be logged in".to_owned()));
    };

    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let workspace = get_workspace_from_rw(&workspace_db_rw)?;

    if PendingFile::has_any_rw(&workspace_db_rw)? {
        return Err(PVCSError::SwitchBranchHasPendingChangesError);
    };

    let bearer_token = local_config.get_session_access_token(&user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    let db_r = db.r_transaction()?;

    let Some(branch) = Branch::get(&db_r, &branch_id)? else {
        return Err(PVCSError::SwitchBranchError(format!("Branch with id {:?} not found", &branch_id)));
    };

    let mut new_workspace = workspace.clone();
    new_workspace.working_parent = Branch::get_latest_working_parent(&db_r, &branch.branch_id)?;

    workspace_db_rw.update(workspace, new_workspace)?;
    workspace_db_rw.commit()?;

    Ok(())
}
