pub mod branch;
pub mod commit;
pub mod createworkspace;
pub mod findbranches;
pub mod findcommits;
pub mod heartbeat;
pub mod lastupdated;
pub mod merge;
pub mod mergeresolve;
pub mod signin;
pub mod signout;
pub mod switchtobranch;
pub mod switchtocommit;

use std::collections::HashMap;

use crate::db::{branch::{Branch, BranchId}, commit::CommitId, datetime::DateTime};

#[derive(Debug, Clone, PartialEq)]
pub struct CommitDisplayData {
    pub commit_id: CommitId,
    pub message: String,
    pub creation_time: DateTime,
    pub branch_name: String,
    pub branch_id: BranchId,
    pub user_email: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BranchDisplayData {
    pub branch: Branch,
}

#[derive(Debug, Clone)]
pub struct BranchParentDisplayData {
    pub branch: Branch,
    pub parent_branch: Branch,
}

#[derive(Debug, Default, Clone)]
pub struct FindCommitsAndDisplayData {
    pub commits: Vec<CommitDisplayData>,
    pub branches: HashMap<BranchId, Branch>,
    pub branch_parents: HashMap<BranchId, BranchParentDisplayData>,
}
