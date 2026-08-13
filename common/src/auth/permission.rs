use enum_iterator::Sequence;
use ignorable::PartialEq;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::{role::Role, rolepermission::RolePermission};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Sequence, toasty::Embed)]
pub enum PermissionType {
    UserCreate,
    UserDelete,
    UserList,
    PermissionList,
    PermissionEdit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Embed)]
pub struct PermissionId(Uuid);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Permission {
    #[key]
    #[auto]
    pub id: PermissionId,
    #[index]
    pub permission_type: PermissionType,

    #[has_many]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role_permissions: toasty::Deferred<Vec<RolePermission>>,

    #[has_many(via = role_permissions.role)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    roles: toasty::Deferred<Vec<Role>>,
}
