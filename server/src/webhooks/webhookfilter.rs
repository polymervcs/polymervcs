use common::{auth::{eventtype::EventType, webhook::Webhook}, db::lockrulematcher::compile_branch_pattern};
use globset::GlobMatcher;

use crate::events::eventdetails::EventDetails;

/// Which events a webhook is sent. Whether the webhook is enabled is up to the caller.
#[derive(Debug)]
pub(crate) struct WebhookFilter {
    event_types: Vec<EventType>,
    branch_patterns: Vec<GlobMatcher>,
}

#[cfg_attr(not(test), expect(dead_code, reason = "nothing sends events to webhooks yet"))]
impl WebhookFilter {
    pub(crate) fn new(webhook: &Webhook) -> Result<Self, globset::Error> {
        let branch_patterns = webhook.branch_patterns.iter()
            .map(|pattern| compile_branch_pattern(pattern))
            .collect::<Result<_, _>>()?;
        Ok(Self { event_types: webhook.event_types.clone(), branch_patterns })
    }

    pub(crate) fn matches(&self, details: &EventDetails) -> bool {
        self.event_types.contains(&details.event_type()) && self.matches_branch(&details.full_branch_names())
    }

    // Branch patterns only narrow down events about branches, so ones that aren't are sent whatever the patterns are
    fn matches_branch(&self, full_branch_names: &[&str]) -> bool {
        self.branch_patterns.is_empty()
            || full_branch_names.is_empty()
            || full_branch_names.iter().any(|name| self.branch_patterns.iter().any(|pattern| pattern.is_match(name)))
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/webhooks/webhookfilter.rs"]
mod tests;
