use common::db::{commit::CommitId, lock::LockId};
use serde::Serialize;

use crate::events::{eventbranch::EventBranch, lockretainedcause::LockRetainedCause};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct LockRetained {
    pub cause: LockRetainedCause,
    pub lock_ids: Vec<LockId>,
    pub holder_branches: Vec<EventBranch>,
    pub holder_commit_id: Option<CommitId>,
}
