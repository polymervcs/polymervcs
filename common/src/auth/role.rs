use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::auth::{permission::{Permission, PermissionType}, rolepermission::RolePermission, user::User, userrole::UserRole};

pub const ROLE_ADMIN_ID: RoleId = RoleId::default();
pub const ROLE_DEVELOPER_ID: RoleId = RoleId(Uuid::from_u128(1));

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
];

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, toasty::Embed)]
pub struct RoleId(Uuid);

impl RoleId {
    pub const fn default() -> Self {
        RoleId(Uuid::from_u128(0))
    }

    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        RoleId(Uuid::new_v7(timestamp))
    }
}

impl std::fmt::Display for RoleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.to_string())
    }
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
