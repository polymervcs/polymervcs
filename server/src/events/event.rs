use common::db::user::UserId;
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use crate::events::eventdetails::EventDetails;

#[derive(Debug, Serialize)]
pub(crate) struct Event {
    pub id: Uuid,
    pub timestamp: Timestamp,
    pub revision: Option<u64>,
    pub user_id: Option<UserId>,
    /// Its `type` and `data`.
    #[serde(flatten)]
    pub details: EventDetails,
}

impl Event {
    pub(crate) fn new(revision: Option<u64>, user_id: Option<UserId>, details: EventDetails) -> Self {
        Self { id: Uuid::now_v7(), timestamp: Timestamp::now(), revision, user_id, details }
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/events/event.rs"]
mod tests;
