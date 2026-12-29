use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct BranchRenamed {
    pub branch: EventBranch,
    pub old_full_name: String,
}
