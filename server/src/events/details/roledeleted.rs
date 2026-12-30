use serde::Serialize;

use crate::events::eventrole::EventRole;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct RoleDeleted {
    pub role: EventRole,
}
