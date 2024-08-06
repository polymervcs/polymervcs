use serde::{Deserialize, Serialize};

use crate::db::{commit::CommitId, op::merge::MergeConflict};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct ActiveMerge {
    pub commit_id: CommitId,
    pub conflicts: Vec<MergeConflict>,
}