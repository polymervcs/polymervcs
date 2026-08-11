#[cfg(feature = "non-wasm")]
use ignorable::PartialEq;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[cfg(feature = "non-wasm")]
use crate::auth::{permission::Permission, rolepermission::RolePermission};

pub const ROLE_ADMIN_NAME: &str = "admin";
pub const ROLE_DEVELOPER_NAME: &str = "developer";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Embed))]
pub struct RoleId(Uuid);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
pub struct Role {
    #[cfg_attr(feature = "non-wasm", key, auto)]
    pub id: RoleId,
    #[cfg_attr(feature = "non-wasm", index)]
    pub name: String,

    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", has_many)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role_permissions: toasty::Deferred<Vec<RolePermission>>,

    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", has_many(via = role_permissions.permission))]
    #[ignored(PartialEq)]
    #[serde(skip)]
    permissions: toasty::Deferred<Vec<Permission>>,
}