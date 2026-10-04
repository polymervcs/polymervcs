use serde::{Deserialize, Serialize};

use crate::db::{branch::BranchId, commit::CommitId, op::merge::MergeConflict};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub struct ActiveMerge {
    pub commit_id: CommitId,

    #[column(type = jsonb)]
    pub conflicts: toasty::Json<Vec<MergeConflict>>,
}