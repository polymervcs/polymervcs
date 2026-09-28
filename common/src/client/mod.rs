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
pub mod switch;
pub mod syncdb;
pub mod workspace;

use std::collections::HashMap;

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::db::{branch::{Branch, BranchId}, commit::Commit, onetomany::branchparents::Parent, user::UserId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Store)]
pub struct CommitDisplayData {
    pub commit: Commit,
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Store)]
pub struct BranchDisplayData {
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BranchParentDisplayData {
    pub branch: Branch,
    pub parent_branch: Branch,
    pub parent: Parent,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, Store)]
pub struct FindCommitsAndDisplayData {
    pub commits: Vec<CommitDisplayData>,
    pub branches: HashMap<BranchId, Branch>,
    pub branch_parents: HashMap<BranchId, BranchParentDisplayData>,
    pub branch_full_names: HashMap<BranchId, String>,
}
