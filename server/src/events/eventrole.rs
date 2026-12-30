use common::auth::role::{Role, RoleId};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct EventRole {
    pub id: RoleId,
    pub name: String,
}

impl From<Role> for EventRole {
    fn from(role: Role) -> Self {
        Self { id: role.id, name: role.name }
    }
}
