use common::db::lock::LockId;
use serde::Serialize;

use crate::events::{eventbranch::EventBranch, lockreleasedcause::LockReleasedCause};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct LockReleased {
    pub cause: LockReleasedCause,
    pub lock_ids: Vec<LockId>,
    pub holder_branches: Vec<EventBranch>,
}
