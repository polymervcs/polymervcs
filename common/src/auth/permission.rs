use enum_display::EnumDisplay;
use enum_iterator::Sequence;
use serde::{Deserialize, Serialize};

use crate::auth::{role::Role, rolepermission::RolePermission};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Sequence, EnumDisplay, toasty::Embed)]
pub enum PermissionType {
    BranchList,
    BranchCreate,
    BranchEdit,
    BranchEditOwn,
    BranchDelete,
    BranchDeleteOwn,
    CommitList,
    CommitCreate,
    CommitEdit,
    CommitEditOwn,
    CommitDelete,
    CommitDeleteOwn,
    BlobDownload,
    MergeStart,
    Merge,
    LockList,
    LockCreate,
    LockRelease,
    LockReleaseOwn,
    LockRuleList,
    LockRuleEdit,
    UserCreate,
    UserDelete,
    UserResetPassword,
    UserEditRole,
    UserList,
    PermissionList,
    RoleList,
    RoleEdit,
    WebhookList,
    WebhookEdit,
    ServiceUserEdit,
    DbSync,
    EventStream,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Permission {
    #[key]
    pub permission_type: PermissionType,

    #[has_many]
    #[serde(skip)]
    role_permissions: toasty::Deferred<Vec<RolePermission>>,

    #[has_many(via = role_permissions.role)]
    #[serde(skip)]
    roles: toasty::Deferred<Vec<Role>>,
}
