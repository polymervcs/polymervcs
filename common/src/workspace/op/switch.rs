use chrono::Utc;
use native_db::Database;

use crate::{db::{onetomany::branchparents::Parent, op::{get_branch, get_latest_commit, get_parent_branch}}, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

use super::reset::reset_working_ancestries;

pub async fn switch<'a>(db: &Database<'a>, workspace_db: &Database<'a>, branch_name: &String) -> Result<(), PVCSError>{
    let r = &db.r_transaction()?;
    let Some(switch_branch) = get_branch(&r, &branch_name)? else {
        return Err(PVCSError::SwitchError(format!("Branch {} not found", &branch_name)));
    };

    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("workspace not found".to_owned()));
    };

    let parent = match get_latest_commit(&r, &switch_branch.branch_id)? {
        Some(latest_commit) => Some(Parent::Commit(latest_commit.commit_id)),
        None => match get_parent_branch(&r, &switch_branch)? {
            Some(parent_branch) => Some(Parent::Branch(parent_branch.branch_id)),
            None => None,
        }
    };

    let mut new_workspace = workspace.clone();
    new_workspace.working_parent = parent;
    new_workspace.working_branch_id = switch_branch.branch_id;

    let rw = workspace_db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    reset_working_ancestries(&rw, Utc::now())?;
    rw.commit()?;

    Ok(())
}
