use axum_typed_multipart::TryFromMultipart;
use chrono::Utc;
use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::{Branch, BranchId}, onetomany::{branchparents::{BranchParents, BranchParentsId}, repositorybranches::{RepositoryBranches, RepositoryBranchesId}}, repository::RepositoryId}, pvcserror::PVCSError};

use super::{get_child_branch, get_parent_commit};

#[derive(Debug, Deserialize, Serialize, Clone, TryFromMultipart)]
pub struct BranchArgs {
    pub repository_id: RepositoryId,
    pub name: String,
    pub working_branch_id: BranchId,
}

pub fn branch(db: &Database, args: BranchArgs) -> Result<(), PVCSError> {
    let r = db.r_transaction()?;

    let Some(working_branch) = r.get().primary::<Branch>(&args.working_branch_id)? else {
        return Err(PVCSError::FindError("Working Branch does not exist".to_owned()));
    };

    let None = get_child_branch(&r, &working_branch, &args.name)? else {
        return Err(PVCSError::FindError(format!("A branch named {} is already a child branch of {}", &args.name, &working_branch.name)));
    };
    
    let Some(parent_commit) = get_parent_commit(&r, &working_branch.branch_id)? else {
        return Err(PVCSError::FindError(format!("Parent commit for {} does not exist", &working_branch.name)));
    };

    let now = Utc::now();
    let branch_id = BranchId::new(now);

    let rw = db.rw_transaction()?;
    rw.insert(Branch {
        branch_id: branch_id.clone(),
        name: args.name,
        creation_time: now,
    })?;
    rw.insert(BranchParents {
        branch_branches_id: BranchParentsId::new(now),
        parent_commit_id: parent_commit.commit_id,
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
