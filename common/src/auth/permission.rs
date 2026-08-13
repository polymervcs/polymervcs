#[cfg(feature = "non-wasm")]
use ignorable::PartialEq;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[cfg(feature = "non-wasm")]
use crate::auth::{role::Role, rolepermission::RolePermission};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Embed))]
pub enum PermissionType {
    UserCreate,
    UserDelete,
    UserList,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Embed))]
pub struct PermissionId(Uuid);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
pub struct Permission {
    #[cfg_attr(feature = "non-wasm", key, auto)]
    pub id: PermissionId,
    #[cfg_attr(feature = "non-wasm", index)]
    pub permission_type: PermissionType,

    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", has_many)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role_permissions: toasty::Deferred<Vec<RolePermission>>,

    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", has_many(via = role_permissions.role))]
    #[ignored(PartialEq)]
    #[serde(skip)]
    roles: toasty::Deferred<Vec<Role>>,
}