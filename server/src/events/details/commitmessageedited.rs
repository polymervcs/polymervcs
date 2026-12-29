use common::db::commit::CommitId;
use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct CommitMessageEdited {
    pub commit_id: CommitId,
    pub branch: EventBranch,
    pub old_message: String,
    pub new_message: String,
}
