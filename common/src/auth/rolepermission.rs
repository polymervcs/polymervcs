#[cfg(feature = "non-wasm")]
use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::auth::{permission::PermissionId, role::RoleId};
#[cfg(feature = "non-wasm")]
use crate::auth::{permission::Permission, role::Role};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
#[cfg_attr(feature = "non-wasm", key(role_id, permission_id))]
pub struct RolePermission {
    #[cfg_attr(feature = "non-wasm", index)]
    pub role_id: RoleId,

    #[cfg_attr(feature = "non-wasm", index)]
    pub permission_id: PermissionId,
    
    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", belongs_to(key = role_id, references = id))]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role: toasty::Deferred<Role>,

    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", belongs_to(key = permission_id, references = id))]
    #[ignored(PartialEq)]
    #[serde(skip)]
    permission: toasty::Deferred<Permission>,
}