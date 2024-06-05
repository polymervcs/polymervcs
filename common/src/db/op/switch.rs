use std::env;

use chrono::Utc;
use native_db::DatabaseBuilder;

use crate::{db::{manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::{get_branch, get_latest_commit, open::open, reset::reset};

pub fn switch(branch_name: &String) -> Result<(), VCError>{
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;
    let r = db.r_transaction()?;

    let Some(switch_branch) = get_branch(&r, &branch_name)? else {
        return Err(VCError::SwitchError(format!("Branch {} not found", &branch_name)));
    };

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::SwitchError("Active workspace does not exist".to_owned()));
    };

    if r.scan().primary::<WorkingAncestries>()?.all().count() > 1 {
        return Err(VCError::SwitchError("Cannot switch branches with any pending changes".to_owned()));
    }

    let mut new_workspace = workspace.clone();
    new_workspace.working_commit_id = get_latest_commit(&r, &switch_branch)?.map(|c| c.commit_id);
    new_workspace.working_branch_id = Some(switch_branch.branch_id);

    let rw = db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    reset(&rw, Utc::now())?;
    rw.commit()?;

    Ok(())
}