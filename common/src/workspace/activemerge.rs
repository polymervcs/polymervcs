use serde::{Deserialize, Serialize};

use crate::db::{commit::CommitId, op::merge::MergeConflict};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub struct ActiveMerge {
    pub from_commit_id: CommitId,

    #[column(type = jsonb)]
    pub conflicts: toasty::Json<Vec<MergeConflict>>,
}