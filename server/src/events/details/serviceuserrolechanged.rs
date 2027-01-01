use serde::Serialize;

use crate::events::{eventrole::EventRole, eventserviceuser::EventServiceUser};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ServiceUserRoleChanged {
    pub service_user: EventServiceUser,
    pub role: EventRole,
    pub old_role: EventRole,
}
