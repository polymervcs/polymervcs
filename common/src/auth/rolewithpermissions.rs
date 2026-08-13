use serde::{Deserialize, Serialize};

use crate::auth::permission::PermissionType;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoleWithPermissions {
    pub name: String,
    pub permissions: Vec<PermissionType>,
}
