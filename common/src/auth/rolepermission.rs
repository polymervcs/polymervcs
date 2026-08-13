use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::auth::{permission::{Permission, PermissionId}, role::{Role, RoleId}};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
#[key(role_id, permission_id)]
pub struct RolePermission {
    #[index]
    pub role_id: RoleId,

    #[index]
    pub permission_id: PermissionId,

    #[belongs_to(key = role_id, references = id)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role: toasty::Deferred<Role>,

    #[belongs_to(key = permission_id, references = id)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    permission: toasty::Deferred<Permission>,
}
