use serde::{Deserialize, Serialize};

use crate::db::{commit::CommitId, op::merge::MergeConflict};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub enum ActiveMerge {
    ResolvingMerge {
        #[shared(from_commit_id)]
        from_commit_id: CommitId,

        #[column(type = jsonb)]
        conflicts: toasty::Json<Vec<MergeConflict>>,
    },
    MergeReady {
        #[shared(from_commit_id)]
        from_commit_id: CommitId,
    },
}

impl ActiveMerge {
    pub fn from_commit_id(&self) -> &CommitId {
        match self {
            ActiveMerge::ResolvingMerge { from_commit_id, .. } => from_commit_id,
            ActiveMerge::MergeReady { from_commit_id } => from_commit_id,
        }
    }
}
