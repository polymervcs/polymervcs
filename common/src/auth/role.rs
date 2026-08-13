use ignorable::PartialEq;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::{permission::Permission, rolepermission::RolePermission};

pub const ROLE_ADMIN_NAME: &str = "admin";
pub const ROLE_DEVELOPER_NAME: &str = "developer";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Embed)]
pub struct RoleId(Uuid);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Role {
    #[key]
    #[auto]
    pub id: RoleId,
    #[index]
    pub name: String,

    #[has_many]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role_permissions: toasty::Deferred<Vec<RolePermission>>,

    #[has_many(via = role_permissions.permission)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    permissions: toasty::Deferred<Vec<Permission>>,
}
