use serde::{Deserialize, Serialize};

use crate::{auth::{eventtype::EventType, validation::webhookurl::WebhookUrl}, db::uuidid::uuid_id};

uuid_id! {
    pub struct WebhookId(Uuid);
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Webhook {
    #[key]
    pub id: WebhookId,
    #[unique]
    pub name: String,
    pub url: WebhookUrl,
    pub event_types: Vec<EventType>,
    /// Full branch names or wildcards, as in a lock rule's excluded branches. Empty for every branch.
    /// Events that aren't about a branch are sent whatever these are.
    pub branch_patterns: Vec<String>,
    pub enabled: bool,
}
