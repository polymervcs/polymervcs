use serde::Serialize;

use crate::events::{eventrole::EventRole, eventserviceuser::EventServiceUser};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ServiceUserDeleted {
    pub service_user: EventServiceUser,
    pub role: EventRole,
}
