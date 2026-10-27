use serde::{Deserialize, Serialize};

use crate::db::{branch::{Branch, BranchId}, lockrule::{LockRule, LockRuleId}};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
#[key(lock_rule_id, branch_id)]
pub struct LockRuleDestinations {
    #[index]
    pub lock_rule_id: LockRuleId,
    #[index]
    pub branch_id: BranchId,
    #[belongs_to(references = lock_rule_id)]
    #[serde(skip_serializing, default)]
    pub lock_rule: toasty::Deferred<LockRule>,
    #[belongs_to(references = branch_id)]
    #[serde(skip_serializing, default)]
    pub branch: toasty::Deferred<Branch>,
}
