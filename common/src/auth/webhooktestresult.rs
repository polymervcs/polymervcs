use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebhookTestResult {
    Received { answer: String },
    Failed { reason: String },
}
