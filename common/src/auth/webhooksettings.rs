use serde::{Deserialize, Serialize};

use crate::{auth::{eventtype::EventType, webhook::Webhook}, db::lockrule::validate_branch_pattern};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebhookSettings {
    pub name: String,
    pub url: String,
    pub event_types: Vec<EventType>,
    /// Empty for every branch.
    pub branch_patterns: Vec<String>,
    pub enabled: bool,
}

impl WebhookSettings {
    pub fn validate_name(name: &str) -> Result<(), &'static str> {
        if name.trim().is_empty() {
            return Err("Enter a name for the webhook");
        }
        if name.chars().any(char::is_control) {
            return Err("Webhook names can't contain tabs or line breaks");
        }
        Ok(())
    }

    pub fn validate_event_types(event_types: &[EventType]) -> Result<(), &'static str> {
        if event_types.is_empty() {
            return Err("Choose at least one event");
        }
        Ok(())
    }

    pub fn validate_branch_pattern(pattern: &str) -> Result<(), &'static str> {
        validate_branch_pattern(pattern)
    }
}

impl From<&Webhook> for WebhookSettings {
    fn from(webhook: &Webhook) -> Self {
        Self {
            name: webhook.name.clone(),
            url: webhook.url.to_string(),
            event_types: webhook.event_types.clone(),
            branch_patterns: webhook.branch_patterns.clone(),
            enabled: webhook.enabled,
        }
    }
}
