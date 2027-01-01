//! The JSON receivers get for each event. Receivers are other people's programs, so a change here that isn't only a new
//! field or event type breaks them.

use common::{auth::{permission::PermissionType, role::RoleId, validation::servicename::ServiceName}, db::{commit::CommitId, lock::LockId}};
use serde_json::{Value, json};

use super::*;
use crate::events::{details::{accessdenied::AccessDenied, branchcreated::BranchCreated, branchdeleted::BranchDeleted, branchrenamed::BranchRenamed, commitcreated::CommitCreated, commitdeleted::CommitDeleted, commitmessageedited::CommitMessageEdited, lockacquired::LockAcquired, lockreleased::LockReleased, lockretained::LockRetained, lockrulecreated::LockRuleCreated, lockruledeleted::LockRuleDeleted, lockruleupdated::LockRuleUpdated, rolecreated::RoleCreated, roledeleted::RoleDeleted, rolepermissionschanged::RolePermissionsChanged, rolerenamed::RoleRenamed, servicetokencreated::ServiceTokenCreated, servicetokenrevoked::ServiceTokenRevoked, serviceusercreated::ServiceUserCreated, serviceuserdeleted::ServiceUserDeleted, serviceuserrolechanged::ServiceUserRoleChanged, userdeleted::UserDeleted, userinvited::UserInvited, userjoined::UserJoined, userpasswordreset::UserPasswordReset, userrolechanged::UserRoleChanged}, eventbranch::EventBranch, eventrole::EventRole, eventservicetoken::EventServiceToken, eventserviceuser::EventServiceUser, lockreleasedcause::LockReleasedCause, lockretainedcause::LockRetainedCause, operation::Operation, testdetails::TestDetails, userpasswordresetcause::UserPasswordResetCause};

const USER: &str = "01900000-0000-7000-8000-000000000001";
const AUTHOR: &str = "01900000-0000-7000-8000-000000000002";
const MAIN: &str = "01900000-0000-7000-8000-000000000003";
const FEATURE: &str = "01900000-0000-7000-8000-000000000004";
const EVENT: &str = "01900000-0000-7000-8000-000000000005";
const WORKSPACE: &str = "01900000-0000-7000-8000-000000000006";
const LOCKS: [&str; 2] = ["01900000-0000-7000-8000-000000000007", "01900000-0000-7000-8000-000000000008"];
const LOCK_RULE: &str = "01900000-0000-7000-8000-000000000009";
const TARGET: &str = "01900000-0000-7000-8000-00000000000a";
const SERVICE_TOKEN: &str = "01900000-0000-7000-8000-00000000000b";
const TIME: &str = "2026-12-28T12:00:00Z";

fn main_branch() -> EventBranch {
    EventBranch { id: MAIN.parse().unwrap(), name: "main".to_owned(), full_name: "main".to_owned() }
}

fn feature_branch() -> EventBranch {
    EventBranch { id: FEATURE.parse().unwrap(), name: "feature".to_owned(), full_name: "main/feature".to_owned() }
}

fn main_json() -> Value {
    json!({ "id": MAIN, "name": "main", "full_name": "main" })
}

fn feature_json() -> Value {
    json!({ "id": FEATURE, "name": "feature", "full_name": "main/feature" })
}

fn event(details: EventDetails) -> Event {
    Event {
        id: EVENT.parse().unwrap(),
        timestamp: TIME.parse().unwrap(),
        revision: Some(42),
        user_id: Some(USER.parse().unwrap()),
        details,
    }
}

/// Checks receivers get `event_type` and `data` for `details`, and nothing beyond what every event has, and that webhooks
/// choose it by the same name.
#[track_caller]
fn assert_json(details: EventDetails, event_type: &str, data: Value) {
    assert_eq!(serde_json::to_value(details.event_type()).unwrap(), json!(event_type));
    assert_eq!(serde_json::to_value(event(details)).unwrap(), json!({
        "id": EVENT,
        "type": event_type,
        "timestamp": TIME,
        "revision": 42,
        "user_id": USER,
        "data": data,
    }));
}

#[test]
fn test_event_json() {
    let event = Event {
        id: EVENT.parse().unwrap(),
        timestamp: TIME.parse().unwrap(),
        revision: None,
        user_id: Some(USER.parse().unwrap()),
        details: TestDetails::Test {},
    };
    assert_eq!(serde_json::to_value(event).unwrap(), json!({
        "id": EVENT,
        "type": "Test",
        "timestamp": TIME,
        "revision": null,
        "user_id": USER,
        "data": {},
    }));
}

fn commit_created() -> EventDetails {
    EventDetails::CommitCreated(CommitCreated {
        commit_id: CommitId::new(7),
        branch: feature_branch(),
        parent_commit_id: Some(CommitId::new(6)),
        message: "Fix \"it\"\nproperly".to_owned(),
        workspace_id: WORKSPACE.parse().unwrap(),
        merge_from: Some(CommitId::new(5)),
    })
}

#[test]
fn commit_created_json() {
    assert_json(commit_created(), "CommitCreated", json!({
        "commit_id": 7,
        "branch": feature_json(),
        "parent_commit_id": 6,
        "message": "Fix \"it\"\nproperly",
        "workspace_id": WORKSPACE,
        "merge_from": 5,
    }));
}

#[test]
fn commit_created_json_for_a_first_commit() {
    let details = EventDetails::CommitCreated(CommitCreated {
        commit_id: CommitId::new(0),
        branch: main_branch(),
        parent_commit_id: None,
        message: String::new(),
        workspace_id: WORKSPACE.parse().unwrap(),
        merge_from: None,
    });
    assert_json(details, "CommitCreated", json!({
        "commit_id": 0,
        "branch": main_json(),
        "parent_commit_id": null,
        "message": "",
        "workspace_id": WORKSPACE,
        "merge_from": null,
    }));
}

#[test]
fn commit_message_edited_json() {
    let details = EventDetails::CommitMessageEdited(CommitMessageEdited {
        commit_id: CommitId::new(7),
        branch: main_branch(),
        old_message: "Tpyo".to_owned(),
        new_message: "Typo".to_owned(),
    });
    assert_json(details, "CommitMessageEdited", json!({
        "commit_id": 7,
        "branch": main_json(),
        "old_message": "Tpyo",
        "new_message": "Typo",
    }));
}

#[test]
fn commit_deleted_json() {
    let details = EventDetails::CommitDeleted(CommitDeleted {
        commit_id: CommitId::new(7),
        branch: main_branch(),
        message: "Oops".to_owned(),
        author_id: AUTHOR.parse().unwrap(),
    });
    assert_json(details, "CommitDeleted", json!({
        "commit_id": 7,
        "branch": main_json(),
        "message": "Oops",
        "author_id": AUTHOR,
    }));
}

#[test]
fn branch_created_json() {
    for (parent_commit_id, expected) in [(None, Value::Null), (Some(CommitId::new(7)), json!(7))] {
        let details = EventDetails::BranchCreated(BranchCreated { branch: feature_branch(), parent_branch: main_branch(), parent_commit_id });
        assert_json(details, "BranchCreated", json!({
            "branch": feature_json(),
            "parent_branch": main_json(),
            "parent_commit_id": expected,
        }));
    }
}

#[test]
fn branch_renamed_json() {
    let details = EventDetails::BranchRenamed(BranchRenamed { branch: feature_branch(), old_full_name: "main/faeture".to_owned() });
    assert_json(details, "BranchRenamed", json!({ "branch": feature_json(), "old_full_name": "main/faeture" }));
}

#[test]
fn branch_deleted_json() {
    let details = EventDetails::BranchDeleted(BranchDeleted { branch: feature_branch(), creator_id: AUTHOR.parse().unwrap() });
    assert_json(details, "BranchDeleted", json!({ "branch": feature_json(), "creator_id": AUTHOR }));
}

fn lock_ids() -> Vec<LockId> {
    LOCKS.iter().map(|lock_id| lock_id.parse().unwrap()).collect()
}

#[test]
fn lock_acquired_json() {
    let details = EventDetails::LockAcquired(LockAcquired { lock_ids: lock_ids(), holder_branch: feature_branch(), workspace_id: WORKSPACE.parse().unwrap() });
    assert_json(details, "LockAcquired", json!({ "lock_ids": LOCKS, "holder_branch": feature_json(), "workspace_id": WORKSPACE }));
}

#[test]
fn lock_retained_json() {
    for (cause, cause_json, holder_commit_id, commit_json) in [
        (LockRetainedCause::Released, "Released", None, Value::Null),
        (LockRetainedCause::Committed, "Committed", Some(CommitId::new(7)), json!(7)),
    ] {
        let details = EventDetails::LockRetained(LockRetained { cause, lock_ids: lock_ids(), holder_branches: vec![feature_branch()], holder_commit_id });
        assert_json(details, "LockRetained", json!({
            "cause": cause_json,
            "lock_ids": LOCKS,
            "holder_branches": [feature_json()],
            "holder_commit_id": commit_json,
        }));
    }
}

#[test]
fn lock_released_json() {
    for (cause, cause_json) in [
        (LockReleasedCause::Released, "Released"),
        (LockReleasedCause::Removed, "Removed"),
        (LockReleasedCause::Committed, "Committed"),
    ] {
        let details = EventDetails::LockReleased(LockReleased { cause, lock_ids: lock_ids(), holder_branches: vec![main_branch(), feature_branch()] });
        assert_json(details, "LockReleased", json!({ "cause": cause_json, "lock_ids": LOCKS, "holder_branches": [main_json(), feature_json()] }));
    }
}

#[test]
fn lock_rule_created_json() {
    let details = EventDetails::LockRuleCreated(LockRuleCreated {
        lock_rule_id: LOCK_RULE.parse().unwrap(),
        pattern: "*.png".to_owned(),
        destinations: vec![main_branch(), feature_branch()],
        excluded_branches: vec!["main/experiments/*".to_owned()],
    });
    assert_json(details, "LockRuleCreated", json!({
        "lock_rule_id": LOCK_RULE,
        "pattern": "*.png",
        "destinations": [main_json(), feature_json()],
        "excluded_branches": ["main/experiments/*"],
    }));
}

#[test]
fn lock_rule_updated_json() {
    let details = EventDetails::LockRuleUpdated(LockRuleUpdated {
        lock_rule_id: LOCK_RULE.parse().unwrap(),
        pattern: "*.psd".to_owned(),
        old_pattern: "*.png".to_owned(),
        destinations: vec![feature_branch()],
        old_destinations: vec![main_branch()],
        excluded_branches: vec![],
        old_excluded_branches: vec!["main/experiments/*".to_owned()],
    });
    assert_json(details, "LockRuleUpdated", json!({
        "lock_rule_id": LOCK_RULE,
        "pattern": "*.psd",
        "old_pattern": "*.png",
        "destinations": [feature_json()],
        "old_destinations": [main_json()],
        "excluded_branches": [],
        "old_excluded_branches": ["main/experiments/*"],
    }));
}

#[test]
fn lock_rule_deleted_json() {
    let details = EventDetails::LockRuleDeleted(LockRuleDeleted {
        lock_rule_id: LOCK_RULE.parse().unwrap(),
        pattern: "*.png".to_owned(),
        destinations: vec![main_branch()],
        excluded_branches: vec![],
    });
    assert_json(details, "LockRuleDeleted", json!({
        "lock_rule_id": LOCK_RULE,
        "pattern": "*.png",
        "destinations": [main_json()],
        "excluded_branches": [],
    }));
}

fn admin_role() -> EventRole {
    EventRole { id: RoleId::ADMIN, name: "admin".to_owned() }
}

fn developer_role() -> EventRole {
    EventRole { id: RoleId::DEVELOPER, name: "developer".to_owned() }
}

fn admin_json() -> Value {
    json!({ "id": "00000000-0000-0000-0000-000000000000", "name": "admin" })
}

fn developer_json() -> Value {
    json!({ "id": "00000000-0000-0000-0000-000000000001", "name": "developer" })
}

#[test]
fn user_invited_json() {
    let details = EventDetails::UserInvited(UserInvited { target_user_id: TARGET.parse().unwrap(), role: developer_role() });
    assert_json(details, "UserInvited", json!({ "target_user_id": TARGET, "role": developer_json() }));
}

#[test]
fn user_joined_json() {
    let details = EventDetails::UserJoined(UserJoined { target_user_id: TARGET.parse().unwrap() });
    assert_json(details, "UserJoined", json!({ "target_user_id": TARGET }));
}

#[test]
fn user_deleted_json() {
    let details = EventDetails::UserDeleted(UserDeleted { target_user_id: TARGET.parse().unwrap(), role: developer_role() });
    assert_json(details, "UserDeleted", json!({ "target_user_id": TARGET, "role": developer_json() }));
}

#[test]
fn user_role_changed_json() {
    let details = EventDetails::UserRoleChanged(UserRoleChanged { target_user_id: TARGET.parse().unwrap(), role: admin_role(), old_role: developer_role() });
    assert_json(details, "UserRoleChanged", json!({ "target_user_id": TARGET, "role": admin_json(), "old_role": developer_json() }));
}

#[test]
fn user_password_reset_json() {
    for (cause, cause_json) in [(UserPasswordResetCause::Forced, "Forced"), (UserPasswordResetCause::LinkUsed, "LinkUsed")] {
        let details = EventDetails::UserPasswordReset(UserPasswordReset { cause, target_user_id: TARGET.parse().unwrap() });
        assert_json(details, "UserPasswordReset", json!({ "cause": cause_json, "target_user_id": TARGET }));
    }
}

fn jenkins() -> EventServiceUser {
    EventServiceUser { id: TARGET.parse().unwrap(), name: ServiceName::try_new("jenkins").unwrap() }
}

fn jenkins_json() -> Value {
    json!({ "id": TARGET, "name": "jenkins" })
}

fn nightly() -> EventServiceToken {
    EventServiceToken { id: SERVICE_TOKEN.parse().unwrap(), name: ServiceName::try_new("nightly").unwrap() }
}

fn nightly_json() -> Value {
    json!({ "id": SERVICE_TOKEN, "name": "nightly" })
}

#[test]
fn service_user_created_json() {
    let details = EventDetails::ServiceUserCreated(ServiceUserCreated { service_user: jenkins(), role: developer_role() });
    assert_json(details, "ServiceUserCreated", json!({ "service_user": jenkins_json(), "role": developer_json() }));
}

#[test]
fn service_user_role_changed_json() {
    let details = EventDetails::ServiceUserRoleChanged(ServiceUserRoleChanged { service_user: jenkins(), role: admin_role(), old_role: developer_role() });
    assert_json(details, "ServiceUserRoleChanged", json!({ "service_user": jenkins_json(), "role": admin_json(), "old_role": developer_json() }));
}

#[test]
fn service_user_deleted_json() {
    let details = EventDetails::ServiceUserDeleted(ServiceUserDeleted { service_user: jenkins(), role: developer_role() });
    assert_json(details, "ServiceUserDeleted", json!({ "service_user": jenkins_json(), "role": developer_json() }));
}

#[test]
fn service_token_created_json() {
    for (expires_at, expires_at_json) in [(Some(TIME.parse().unwrap()), json!(TIME)), (None, Value::Null)] {
        let details = EventDetails::ServiceTokenCreated(ServiceTokenCreated { service_token: nightly(), service_user: jenkins(), expires_at });
        assert_json(details, "ServiceTokenCreated", json!({ "service_token": nightly_json(), "service_user": jenkins_json(), "expires_at": expires_at_json }));
    }
}

#[test]
fn service_token_revoked_json() {
    let details = EventDetails::ServiceTokenRevoked(ServiceTokenRevoked { service_token: nightly(), service_user: jenkins() });
    assert_json(details, "ServiceTokenRevoked", json!({ "service_token": nightly_json(), "service_user": jenkins_json() }));
}

#[test]
fn role_created_json() {
    assert_json(EventDetails::RoleCreated(RoleCreated { role: developer_role() }), "RoleCreated", json!({ "role": developer_json() }));
}

#[test]
fn role_renamed_json() {
    let details = EventDetails::RoleRenamed(RoleRenamed { role: developer_role(), old_name: "dev".to_owned() });
    assert_json(details, "RoleRenamed", json!({ "role": developer_json(), "old_name": "dev" }));
}

#[test]
fn role_permissions_changed_json() {
    let details = EventDetails::RolePermissionsChanged(RolePermissionsChanged {
        role: developer_role(),
        permission_types: vec![PermissionType::BranchList, PermissionType::CommitCreate],
        old_permission_types: vec![],
    });
    assert_json(details, "RolePermissionsChanged", json!({
        "role": developer_json(),
        "permission_types": ["BranchList", "CommitCreate"],
        "old_permission_types": [],
    }));
}

#[test]
fn role_deleted_json() {
    assert_json(EventDetails::RoleDeleted(RoleDeleted { role: developer_role() }), "RoleDeleted", json!({ "role": developer_json() }));
}

#[test]
fn access_denied_json() {
    let details = EventDetails::AccessDenied(AccessDenied {
        operation: Operation::GetAllRoles,
        permission_types: vec![PermissionType::PermissionList, PermissionType::RoleList],
        count: 3,
    });
    assert_json(details, "AccessDenied", json!({ "operation": "GetAllRoles", "permission_types": ["PermissionList", "RoleList"], "count": 3 }));
}

/// An event outside the repository, done by no one known, keeps the fields, as null.
#[test]
fn a_missing_revision_and_user_are_null() {
    let json = serde_json::to_value(Event { revision: None, user_id: None, ..event(commit_created()) }).unwrap();
    let fields = json.as_object().unwrap();
    assert_eq!(fields.get("revision"), Some(&Value::Null));
    assert_eq!(fields.get("user_id"), Some(&Value::Null));
}

#[test]
fn a_new_event_has_its_own_id_and_the_time_it_was_made() {
    let before = Timestamp::now();
    let first = Event::new(Some(1), None, commit_created());
    let second = Event::new(Some(1), None, commit_created());

    assert_ne!(first.id, second.id);
    assert_eq!(first.id.get_version_num(), 7);
    assert!((before..=Timestamp::now()).contains(&first.timestamp));
}
