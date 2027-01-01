use jiff::Timestamp;
use serde::Serialize;

use crate::events::{eventservicetoken::EventServiceToken, eventserviceuser::EventServiceUser};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ServiceTokenCreated {
    pub service_token: EventServiceToken,
    pub service_user: EventServiceUser,
    pub expires_at: Option<Timestamp>,
}
