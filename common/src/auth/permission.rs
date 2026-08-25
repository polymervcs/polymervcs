use enum_display::EnumDisplay;
use enum_iterator::Sequence;
use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::auth::{role::Role, rolepermission::RolePermission};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Sequence, EnumDisplay, toasty::Embed)]
pub enum PermissionType {
    BranchList,
    BranchCreate,
    BranchEdit,
    BranchDelete,
    CommitList,
    CommitCreate,
    CommitEdit,
    CommitDelete,
    UserCreate,
    UserDelete,
    UserList,
    PermissionList,
    RoleList,
    RoleEdit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Permission {
    #[key]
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
