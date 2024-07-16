use chrono::Utc;
use native_db::Database;

use crate::{db::op::{get_branch, get_latest_commit}, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

use super::reset::reset;

pub async fn switch<'a>(db: &Database<'a>, workspace_db: &Database<'a>, branch_name: &String) -> Result<(), PVCSError>{
    let Some(switch_branch) = get_branch(&db.r_transaction()?, &branch_name)? else {
        return Err(PVCSError::SwitchError(format!("Branch {} not found", &branch_name)));
    };

    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("workspace not found".to_owned()));
    };

    let mut new_workspace = workspace.clone();
    new_workspace.working_commit_id = get_latest_commit(&db.r_transaction()?, &switch_branch)?.map(|c| c.commit_id);
    new_workspace.working_branch_id = switch_branch.branch_id;

    let rw = workspace_db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    reset(&rw, Utc::now())?;
    rw.commit()?;

    Ok(())
}