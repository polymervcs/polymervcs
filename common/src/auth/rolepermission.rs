use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::auth::{permission::{Permission, PermissionType}, role::{Role, RoleId}};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
#[key(role_id, permission_type)]
pub struct RolePermission {
    #[index]
    pub role_id: RoleId,

    #[index]
    pub permission_type: PermissionType,

    #[belongs_to(key = role_id, references = id)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role: toasty::Deferred<Role>,

    #[belongs_to(key = permission_type, references = permission_type)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    permission: toasty::Deferred<Permission>,
}
