use common::auth::eventtype::EventType;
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

impl EventDetails {
    pub(crate) fn event_type(&self) -> EventType {
        match self {
            Self::CommitCreated(_) => EventType::CommitCreated,
            Self::CommitMessageEdited(_) => EventType::CommitMessageEdited,
            Self::CommitDeleted(_) => EventType::CommitDeleted,
            Self::BranchCreated(_) => EventType::BranchCreated,
            Self::BranchRenamed(_) => EventType::BranchRenamed,
            Self::BranchDeleted(_) => EventType::BranchDeleted,
        }
    }

    /// The full names of the branch it happened to: both of them if it was renamed, and none if it isn't about a branch.
    pub(crate) fn full_branch_names(&self) -> Vec<&str> {
        match self {
            Self::CommitCreated(CommitCreated { branch, .. })
            | Self::CommitMessageEdited(CommitMessageEdited { branch, .. })
            | Self::CommitDeleted(CommitDeleted { branch, .. })
            | Self::BranchCreated(BranchCreated { branch, .. })
            | Self::BranchDeleted(BranchDeleted { branch, .. }) => vec![&branch.full_name],
            Self::BranchRenamed(BranchRenamed { branch, old_full_name }) => vec![old_full_name, &branch.full_name],
        }
    }
}
