use chrono::Utc;
use native_db::{transaction::RTransaction, Database};

use crate::{db::{branch::Branch, onetomany::branchparents::Parent, op::{get_branch, get_child_branch, get_commit_branch, get_latest_commit, get_parent_branch}}, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

use super::reset::reset;

pub async fn switch<'a>(db: &Database<'a>, workspace_db: &Database<'a>, branch_name: &String) -> Result<(), PVCSError>{
    let r = &db.r_transaction()?;
    let Some(switch_branch) = get_branch(&r, &branch_name)? else {
        return Err(PVCSError::SwitchError(format!("Branch {} not found", &branch_name)));
    };

    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("workspace not found".to_owned()));
    };

    let parent = match get_latest_commit(&r, &switch_branch)? {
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
    reset(&rw, Utc::now())?;
    rw.commit()?;

    Ok(())
}
