use common::auth::permission::PermissionType;
use serde::Serialize;

use crate::events::eventrole::EventRole;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct RolePermissionsChanged {
    pub role: EventRole,
    pub permission_types: Vec<PermissionType>,
    pub old_permission_types: Vec<PermissionType>,
}
