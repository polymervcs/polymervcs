use std::env;

use chrono::Utc;
use native_db::DatabaseBuilder;

use crate::{db::{branch::{Branch, BranchId}, onetomany::{branchbranches::{BranchBranches, BranchBranchesId}, repositorybranches::{RepositoryBranches, RepositoryBranchesId}}, op::open::open, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::get_child_branch;

pub fn branch(name: &str) -> Result<(), VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    let Some(working_branch_id) = &workspace.working_branch_id else {
        return Err(VCError::CommitError("Working Branch ID does not exist".to_owned()));
    };      

    let Some(working_branch) = r.get().primary::<Branch>(working_branch_id.0)? else {
        return Err(VCError::CommitError("Working Branch does not exist".to_owned()));
    };

    let None = get_child_branch(&r, &working_branch, name)? else {
        return Err(VCError::CommitError(format!("A branch named {} is already a child branch of {}", name, &working_branch.name)));
    };

    let now = Utc::now();
    let branch_id = BranchId::new(now);

    let mut new_workspace = workspace.clone();
    new_workspace.working_branch_id = Some(branch_id.clone());
    new_workspace.working_commit_id = workspace.working_commit_id.clone();

    let rw = db.rw_transaction()?;
    rw.insert(Branch {
        branch_id: branch_id.clone(),
        name: name.to_owned(),
        creation_time: now,
    })?;
    rw.insert(BranchBranches {
        branch_branches_id: BranchBranchesId::new(now),
        parent_branch_id: working_branch_id.clone(),
        branch_id: branch_id.clone(),
    })?;
    rw.insert(RepositoryBranches {
        repository_branches_id: RepositoryBranchesId::new(now),
        repository_id: workspace.repository_id,
        branch_id: branch_id.clone(),
    })?;
    rw.update(workspace, new_workspace)?;
    rw.commit()?;


    Ok(())
}
