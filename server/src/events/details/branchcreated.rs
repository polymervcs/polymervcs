use common::db::commit::CommitId;
use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct BranchCreated {
    pub branch: EventBranch,
    pub parent_branch: EventBranch,
    pub parent_commit_id: Option<CommitId>,
}
