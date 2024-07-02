
use chrono::Utc;
use native_db::Database;

use crate::{db::op::{get_branch, get_latest_commit}, vcerror::VCError, workspace::{manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}};

use super::reset::reset;

pub fn switch(db: &Database, workspace_db: &Database, branch_name: &String) -> Result<(), VCError>{
    let Some(switch_branch) = get_branch(&db.r_transaction()?, &branch_name)? else {
        return Err(VCError::SwitchError(format!("Branch {} not found", &branch_name)));
    };

    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(VCError::SwitchError("Active workspace does not exist".to_owned()));
    };

    if workspace_db.r_transaction()?.scan().primary::<WorkingAncestries>()?.all().count() > 1 {
        return Err(VCError::SwitchError("Cannot switch branches with any pending changes".to_owned()));
    }

    let mut new_workspace = workspace.clone();
    new_workspace.working_commit_id = get_latest_commit(&db.r_transaction()?, &switch_branch)?.map(|c| c.commit_id);
    new_workspace.working_branch_id = switch_branch.branch_id;

    let rw = workspace_db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    reset(&rw, Utc::now())?;
    rw.commit()?;

    Ok(())
}