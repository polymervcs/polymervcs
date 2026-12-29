use serde::Serialize;

use crate::events::details::{branchcreated::BranchCreated, branchdeleted::BranchDeleted, branchrenamed::BranchRenamed, commitcreated::CommitCreated, commitdeleted::CommitDeleted, commitmessageedited::CommitMessageEdited};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "data")]
pub(crate) enum EventDetails {
    CommitCreated(CommitCreated),
    CommitMessageEdited(CommitMessageEdited),
    CommitDeleted(CommitDeleted),
    #[cfg_attr(not(test), expect(dead_code, reason = "no operation publishes it yet"))]
    BranchCreated(BranchCreated),
    #[cfg_attr(not(test), expect(dead_code, reason = "no operation publishes it yet"))]
    BranchRenamed(BranchRenamed),
    #[cfg_attr(not(test), expect(dead_code, reason = "no operation publishes it yet"))]
    BranchDeleted(BranchDeleted),
}
