use common::db::{commit::CommitId, user::UserId};
use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct CommitDeleted {
    pub commit_id: CommitId,
    pub branch: EventBranch,
    pub message: String,
    pub author_id: UserId,
}
