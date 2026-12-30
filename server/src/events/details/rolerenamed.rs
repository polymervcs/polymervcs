use serde::Serialize;

use crate::events::eventrole::EventRole;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct RoleRenamed {
    pub role: EventRole,
    pub old_name: String,
}
