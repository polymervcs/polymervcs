use serde::Serialize;

use crate::events::details::{branchcreated::BranchCreated, branchdeleted::BranchDeleted, branchrenamed::BranchRenamed, commitcreated::CommitCreated, commitdeleted::CommitDeleted, commitmessageedited::CommitMessageEdited};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "data")]
pub(crate) enum EventDetails {
    CommitCreated(CommitCreated),
    CommitMessageEdited(CommitMessageEdited),
    CommitDeleted(CommitDeleted),
    BranchCreated(BranchCreated),
    BranchRenamed(BranchRenamed),
    BranchDeleted(BranchDeleted),
}
