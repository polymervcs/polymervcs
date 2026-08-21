use serde::{Deserialize, Serialize};

use ignorable::PartialEq;
use crate::db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
#[key(branch_id, commit_id)]
pub struct BranchCommits {
    #[index]
    pub branch_id: BranchId,
    #[unique]
    pub commit_id: CommitId,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[belongs_to(references = branch_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing, default)]
    pub branch: toasty::Deferred<Branch>,
    #[belongs_to(references = commit_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing, default)]
    pub commit: toasty::Deferred<Commit>,
}
