use axum_typed_multipart::TryFromMultipart;
use chrono::Utc;
use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::{Branch, BranchId}, onetomany::{branchbranches::{BranchBranches, BranchBranchesId}, repositorybranches::{RepositoryBranches, RepositoryBranchesId}}, repository::RepositoryId}, vcerror::VCError};

use super::get_child_branch;

#[derive(Debug, Deserialize, Serialize, Clone, TryFromMultipart)]
pub struct BranchArgs {
    pub repository_id: RepositoryId,
    pub name: String,
    pub working_branch_id: BranchId,
}

pub fn branch(db: &Database, args: BranchArgs) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let Some(working_branch) = r.get().primary::<Branch>(&args.working_branch_id)? else {
        return Err(VCError::BranchError("Working Branch does not exist".to_owned()));
    };

    let None = get_child_branch(&r, &working_branch, &args.name)? else {
        return Err(VCError::BranchError(format!("A branch named {} is already a child branch of {}", &args.name, &working_branch.name)));
    };

    let now = Utc::now();
    let branch_id = BranchId::new(now);

    let rw = db.rw_transaction()?;
    rw.insert(Branch {
        branch_id: branch_id.clone(),
        name: args.name,
        creation_time: now,
    })?;
    rw.insert(BranchBranches {
        branch_branches_id: BranchBranchesId::new(now),
        parent_branch_id: args.working_branch_id,
        branch_id: branch_id.clone(),
    })?;
    rw.insert(RepositoryBranches {
        repository_branches_id: RepositoryBranchesId::new(now),
        repository_id: args.repository_id,
        branch_id: branch_id.clone(),
    })?;
    rw.commit()?;

    Ok(())
}
