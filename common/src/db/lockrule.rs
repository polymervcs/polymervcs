use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::manytomany::lockruledestinations::LockRuleDestinations;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Embed)]
pub struct LockRuleId(pub Uuid);

impl LockRuleId {
    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        LockRuleId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct LockRule {
    #[key]
    pub lock_rule_id: LockRuleId,
    #[has_many]
    #[serde(skip_serializing, default)]
    pub destinations: toasty::Deferred<Vec<LockRuleDestinations>>,
    // Full branch names or wildcards, e.g. "main/experiment", "main/experiments/*", "*/art-concepts/*"
    pub excluded_branches: Vec<String>,
    // Ordered file patterns ("*.png", "**/Library/*.prefs"); a leading '!' never locks, later rules win
    pub rules: Vec<String>,
}
