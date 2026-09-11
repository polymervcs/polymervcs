pub mod branch;
pub mod commit;
pub mod findbranches;
pub mod findcommits;
pub mod findusers;
pub mod heartbeat;
pub mod lastupdated;
pub mod merge;
pub mod mergeresolve;
pub mod refresh;
pub mod signin;
pub mod signout;
pub mod switchtocommit;
pub mod syncdb;
pub mod workspace;

use std::collections::HashMap;

use crate::db::{branch::{Branch, BranchId}, commit::CommitId, onetomany::branchparents::Parent, user::UserId};

#[derive(Debug, Clone, PartialEq)]
pub struct CommitDisplayData {
    pub commit_id: CommitId,
    pub message: String,
    pub creation_time: jiff::Timestamp,
    pub branch_name: String,
    pub branch_id: BranchId,
    pub user_id: UserId,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BranchDisplayData {
    pub branch: Branch,
}

#[derive(Debug, Clone)]
pub struct BranchParentDisplayData {
    pub branch: Branch,
    pub parent_branch: Branch,
    pub parent: Parent,
}

#[derive(Debug, Default, Clone)]
pub struct FindCommitsAndDisplayData {
    pub commits: Vec<CommitDisplayData>,
    pub branches: HashMap<BranchId, Branch>,
    pub branch_parents: HashMap<BranchId, BranchParentDisplayData>,
    pub branch_full_names: HashMap<BranchId, String>,
}
