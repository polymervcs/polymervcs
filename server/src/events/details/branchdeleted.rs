use common::db::user::UserId;
use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct BranchDeleted {
    pub branch: EventBranch,
    pub creator_id: UserId,
}
