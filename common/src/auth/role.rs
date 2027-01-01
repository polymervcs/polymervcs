use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::uuidid::uuid_id;
use crate::auth::{permission::{Permission, PermissionType}, rolepermission::RolePermission, user::User, userrole::UserRole};

pub const ROLE_ADMIN_NAME: &str = "admin";
pub const ROLE_DEVELOPER_NAME: &str = "developer";

pub const ROLE_DEVELOPER_DEFAULT_PERMISSIONS: &[PermissionType] = &[
    PermissionType::BranchList,
    PermissionType::BranchCreate,
    PermissionType::BranchEditOwn,
    PermissionType::BranchDeleteOwn,
    PermissionType::CommitList,
    PermissionType::CommitCreate,
    PermissionType::CommitEditOwn,
    PermissionType::CommitDeleteOwn,
    PermissionType::BlobDownload,
    PermissionType::MergeStart,
    PermissionType::Merge,
    PermissionType::LockList,
    PermissionType::LockCreate,
    PermissionType::LockReleaseOwn,
    PermissionType::LockRuleList,
    PermissionType::UserList,
    PermissionType::PermissionList,
    PermissionType::RoleList,
    PermissionType::DbSync,
];

uuid_id! {
    pub struct RoleId(Uuid);
}

impl RoleId {
    /// The admin role, which has every permission and can't be changed.
    pub const ADMIN: RoleId = RoleId(Uuid::nil());
    /// The developer role, made with `ROLE_DEVELOPER_DEFAULT_PERMISSIONS`.
    pub const DEVELOPER: RoleId = RoleId(Uuid::from_u128(1));
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Role {
    #[key]
    #[auto]
    pub id: RoleId,
    #[index]
    pub name: String,

    #[has_many]
    #[serde(skip)]
    role_permissions: toasty::Deferred<Vec<RolePermission>>,

    #[has_many(via = role_permissions.permission)]
    #[serde(skip)]
    permissions: toasty::Deferred<Vec<Permission>>,

    #[has_many]
    #[serde(skip)]
    user_roles: toasty::Deferred<Vec<UserRole>>,

    #[has_many(via = user_roles.user)]
    #[serde(skip)]
    users: toasty::Deferred<Vec<User>>,
}
