use common::db::{commit::CommitId, workspaceid::WorkspaceId};
use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct CommitCreated {
    pub commit_id: CommitId,
    pub branch: EventBranch,
    pub parent_commit_id: Option<CommitId>,
    pub message: String,
    pub workspace_id: WorkspaceId,
    pub merge_from: Option<CommitId>,
}
