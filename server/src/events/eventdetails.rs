use common::auth::eventtype::EventType;
use serde::Serialize;

use crate::events::details::{accessdenied::AccessDenied, branchcreated::BranchCreated, branchdeleted::BranchDeleted, branchrenamed::BranchRenamed, commitcreated::CommitCreated, commitdeleted::CommitDeleted, commitmessageedited::CommitMessageEdited, lockacquired::LockAcquired, lockreleased::LockReleased, lockretained::LockRetained, lockrulecreated::LockRuleCreated, lockruledeleted::LockRuleDeleted, lockruleupdated::LockRuleUpdated, rolecreated::RoleCreated, roledeleted::RoleDeleted, rolepermissionschanged::RolePermissionsChanged, rolerenamed::RoleRenamed, servicetokencreated::ServiceTokenCreated, servicetokenrevoked::ServiceTokenRevoked, serviceusercreated::ServiceUserCreated, serviceuserdeleted::ServiceUserDeleted, serviceuserrolechanged::ServiceUserRoleChanged, userdeleted::UserDeleted, userinvited::UserInvited, userjoined::UserJoined, userpasswordreset::UserPasswordReset, userrolechanged::UserRoleChanged};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "data")]
pub(crate) enum EventDetails {
    CommitCreated(CommitCreated),
    CommitMessageEdited(CommitMessageEdited),
    CommitDeleted(CommitDeleted),
    BranchCreated(BranchCreated),
    BranchRenamed(BranchRenamed),
    BranchDeleted(BranchDeleted),
    LockAcquired(LockAcquired),
    LockRetained(LockRetained),
    LockReleased(LockReleased),
    LockRuleCreated(LockRuleCreated),
    LockRuleUpdated(LockRuleUpdated),
    LockRuleDeleted(LockRuleDeleted),
    UserInvited(UserInvited),
    UserJoined(UserJoined),
    UserDeleted(UserDeleted),
    UserRoleChanged(UserRoleChanged),
    UserPasswordReset(UserPasswordReset),
    RoleCreated(RoleCreated),
    RoleRenamed(RoleRenamed),
    RolePermissionsChanged(RolePermissionsChanged),
    RoleDeleted(RoleDeleted),
    AccessDenied(AccessDenied),
    ServiceUserCreated(ServiceUserCreated),
    ServiceUserRoleChanged(ServiceUserRoleChanged),
    ServiceUserDeleted(ServiceUserDeleted),
    ServiceTokenCreated(ServiceTokenCreated),
    ServiceTokenRevoked(ServiceTokenRevoked),
}

impl EventDetails {
    pub(crate) fn event_type(&self) -> EventType {
        match self {
            Self::CommitCreated(_) => EventType::CommitCreated,
            Self::CommitMessageEdited(_) => EventType::CommitMessageEdited,
            Self::CommitDeleted(_) => EventType::CommitDeleted,
            Self::BranchCreated(_) => EventType::BranchCreated,
            Self::BranchRenamed(_) => EventType::BranchRenamed,
            Self::BranchDeleted(_) => EventType::BranchDeleted,
            Self::LockAcquired(_) => EventType::LockAcquired,
            Self::LockRetained(_) => EventType::LockRetained,
            Self::LockReleased(_) => EventType::LockReleased,
            Self::LockRuleCreated(_) => EventType::LockRuleCreated,
            Self::LockRuleUpdated(_) => EventType::LockRuleUpdated,
            Self::LockRuleDeleted(_) => EventType::LockRuleDeleted,
            Self::UserInvited(_) => EventType::UserInvited,
            Self::UserJoined(_) => EventType::UserJoined,
            Self::UserDeleted(_) => EventType::UserDeleted,
            Self::UserRoleChanged(_) => EventType::UserRoleChanged,
            Self::UserPasswordReset(_) => EventType::UserPasswordReset,
            Self::RoleCreated(_) => EventType::RoleCreated,
            Self::RoleRenamed(_) => EventType::RoleRenamed,
            Self::RolePermissionsChanged(_) => EventType::RolePermissionsChanged,
            Self::RoleDeleted(_) => EventType::RoleDeleted,
            Self::AccessDenied(_) => EventType::AccessDenied,
            Self::ServiceUserCreated(_) => EventType::ServiceUserCreated,
            Self::ServiceUserRoleChanged(_) => EventType::ServiceUserRoleChanged,
            Self::ServiceUserDeleted(_) => EventType::ServiceUserDeleted,
            Self::ServiceTokenCreated(_) => EventType::ServiceTokenCreated,
            Self::ServiceTokenRevoked(_) => EventType::ServiceTokenRevoked,
        }
    }

    /// The full names of the branch it happened to: both of them if it was renamed, and none if it isn't about a branch. For
    /// locks, it's the branches that hold them, or held them if they're released. A lock rule isn't about a branch, though it names
    /// some.
    pub(crate) fn full_branch_names(&self) -> Vec<&str> {
        match self {
            Self::CommitCreated(CommitCreated { branch, .. })
            | Self::CommitMessageEdited(CommitMessageEdited { branch, .. })
            | Self::CommitDeleted(CommitDeleted { branch, .. })
            | Self::BranchCreated(BranchCreated { branch, .. })
            | Self::BranchDeleted(BranchDeleted { branch, .. }) => vec![&branch.full_name],
            Self::BranchRenamed(BranchRenamed { branch, old_full_name }) => vec![old_full_name, &branch.full_name],
            Self::LockAcquired(LockAcquired { holder_branch, .. }) => vec![&holder_branch.full_name],
            Self::LockRetained(LockRetained { holder_branches, .. })
            | Self::LockReleased(LockReleased { holder_branches, .. }) => holder_branches.iter().map(|branch| branch.full_name.as_str()).collect(),
            Self::LockRuleCreated(_) | Self::LockRuleUpdated(_) | Self::LockRuleDeleted(_)
            | Self::UserInvited(_) | Self::UserJoined(_) | Self::UserDeleted(_) | Self::UserRoleChanged(_) | Self::UserPasswordReset(_)
            | Self::ServiceUserCreated(_) | Self::ServiceUserRoleChanged(_) | Self::ServiceUserDeleted(_)
            | Self::ServiceTokenCreated(_) | Self::ServiceTokenRevoked(_)
            | Self::RoleCreated(_) | Self::RoleRenamed(_) | Self::RolePermissionsChanged(_) | Self::RoleDeleted(_)
            | Self::AccessDenied(_) => vec![],
        }
    }
}
