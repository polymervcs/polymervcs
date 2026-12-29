use common::db::{lock::LockId, workspaceid::WorkspaceId};
use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct LockAcquired {
    pub lock_ids: Vec<LockId>,
    pub holder_branch: EventBranch,
    pub workspace_id: WorkspaceId,
}
