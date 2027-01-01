use enum_display::EnumDisplay;
use enum_iterator::Sequence;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Sequence, EnumDisplay, toasty::Embed)]
pub enum EventType {
    CommitCreated,
    CommitMessageEdited,
    CommitDeleted,
    BranchCreated,
    BranchRenamed,
    BranchDeleted,
    LockAcquired,
    LockRetained,
    LockReleased,
    LockRuleCreated,
    LockRuleUpdated,
    LockRuleDeleted,
    UserInvited,
    UserJoined,
    UserDeleted,
    UserRoleChanged,
    UserPasswordReset,
    RoleCreated,
    RoleRenamed,
    RolePermissionsChanged,
    RoleDeleted,
    AccessDenied,
    ServiceUserCreated,
    ServiceUserRoleChanged,
    ServiceUserDeleted,
    ServiceTokenCreated,
    ServiceTokenRevoked,
}
