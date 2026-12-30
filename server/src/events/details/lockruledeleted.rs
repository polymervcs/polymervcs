use common::db::lockrule::LockRuleId;
use serde::Serialize;

use crate::events::eventbranch::EventBranch;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct LockRuleDeleted {
    pub lock_rule_id: LockRuleId,
    pub pattern: String,
    pub destinations: Vec<EventBranch>,
    pub excluded_branches: Vec<String>,
}
