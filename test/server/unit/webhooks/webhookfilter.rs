//! Which events a webhook is sent: the types it chose, on the branches its patterns match.

use common::{auth::{role::RoleId, servicetoken::ServiceTokenId, validation::{servicename::ServiceName, webhookurl::WebhookUrl}, webhook::WebhookId}, db::{commit::CommitId, lockrule::LockRuleId, user::UserId}};
use jiff::Timestamp;

use super::*;
use crate::events::{details::{accessdenied::AccessDenied, branchcreated::BranchCreated, branchdeleted::BranchDeleted, branchrenamed::BranchRenamed, commitcreated::CommitCreated, commitdeleted::CommitDeleted, commitmessageedited::CommitMessageEdited, lockacquired::LockAcquired, lockreleased::LockReleased, lockretained::LockRetained, lockrulecreated::LockRuleCreated, lockruledeleted::LockRuleDeleted, lockruleupdated::LockRuleUpdated, rolecreated::RoleCreated, roledeleted::RoleDeleted, rolepermissionschanged::RolePermissionsChanged, rolerenamed::RoleRenamed, servicetokencreated::ServiceTokenCreated, servicetokenrevoked::ServiceTokenRevoked, serviceusercreated::ServiceUserCreated, serviceuserdeleted::ServiceUserDeleted, serviceuserrolechanged::ServiceUserRoleChanged, userdeleted::UserDeleted, userinvited::UserInvited, userjoined::UserJoined, userpasswordreset::UserPasswordReset, userrolechanged::UserRoleChanged}, eventbranch::EventBranch, eventrole::EventRole, eventservicetoken::EventServiceToken, eventserviceuser::EventServiceUser, lockreleasedcause::LockReleasedCause, lockretainedcause::LockRetainedCause, operation::Operation, userpasswordresetcause::UserPasswordResetCause};

fn filter(event_types: &[EventType], branch_patterns: &[&str]) -> Result<WebhookFilter, globset::Error> {
    WebhookFilter::new(&Webhook {
        id: WebhookId::new(&Timestamp::now()),
        name: "Build".to_owned(),
        url: WebhookUrl::try_new("https://ci.example.com/").unwrap(),
        event_types: event_types.to_vec(),
        branch_patterns: branch_patterns.iter().map(|&pattern| pattern.to_owned()).collect(),
        enabled: true,
    })
}

/// A filter for every type of event.
fn on_branches(branch_patterns: &[&str]) -> WebhookFilter {
    filter(&enum_iterator::all::<EventType>().collect::<Vec<_>>(), branch_patterns).unwrap()
}

fn branch(full_name: &str) -> EventBranch {
    let name = full_name.rsplit('/').next().unwrap().to_owned();
    EventBranch { id: Default::default(), name, full_name: full_name.to_owned() }
}

/// One of each type of event that's about a branch, all on the branch `full_name`. The new branch was made from one named `parent`.
fn events_on(full_name: &str) -> Vec<EventDetails> {
    let branch = branch(full_name);
    let commit_id = CommitId::new(7);
    vec![
        EventDetails::CommitCreated(CommitCreated {
            commit_id,
            branch: branch.clone(),
            parent_commit_id: None,
            message: String::new(),
            workspace_id: "01900000-0000-7000-8000-000000000001".parse().unwrap(),
            merge_from: None,
        }),
        EventDetails::CommitMessageEdited(CommitMessageEdited { commit_id, branch: branch.clone(), old_message: String::new(), new_message: String::new() }),
        EventDetails::CommitDeleted(CommitDeleted { commit_id, branch: branch.clone(), message: String::new(), author_id: Default::default() }),
        EventDetails::BranchCreated(BranchCreated { branch: branch.clone(), parent_branch: self::branch("parent"), parent_commit_id: None }),
        EventDetails::BranchRenamed(BranchRenamed { branch: branch.clone(), old_full_name: full_name.to_owned() }),
        EventDetails::BranchDeleted(BranchDeleted { branch: branch.clone(), creator_id: Default::default() }),
        EventDetails::LockAcquired(LockAcquired { lock_ids: vec![], holder_branch: branch.clone(), workspace_id: "01900000-0000-7000-8000-000000000001".parse().unwrap() }),
        EventDetails::LockRetained(LockRetained { cause: LockRetainedCause::Committed, lock_ids: vec![], holder_branches: vec![branch.clone()], holder_commit_id: Some(commit_id) }),
        EventDetails::LockReleased(LockReleased { cause: LockReleasedCause::Released, lock_ids: vec![], holder_branches: vec![branch] }),
    ]
}

/// One of each type of lock rule event, all for a rule toward the branch `destination`.
fn lock_rule_events(destination: &str) -> Vec<EventDetails> {
    let lock_rule_id = LockRuleId::new(&Timestamp::now());
    let destinations = vec![branch(destination)];
    vec![
        EventDetails::LockRuleCreated(LockRuleCreated { lock_rule_id, pattern: "*.png".to_owned(), destinations: destinations.clone(), excluded_branches: vec![] }),
        EventDetails::LockRuleUpdated(LockRuleUpdated {
            lock_rule_id,
            pattern: "*.png".to_owned(),
            old_pattern: "*.psd".to_owned(),
            destinations: destinations.clone(),
            old_destinations: destinations.clone(),
            excluded_branches: vec![],
            old_excluded_branches: vec![],
        }),
        EventDetails::LockRuleDeleted(LockRuleDeleted { lock_rule_id, pattern: "*.png".to_owned(), destinations, excluded_branches: vec![] }),
    ]
}

/// One of each type of event about a user or a role, or what they let someone do.
fn user_and_role_events() -> Vec<EventDetails> {
    let target_user_id = UserId::new(&Timestamp::now());
    let role = EventRole { id: RoleId::DEVELOPER, name: "developer".to_owned() };
    vec![
        EventDetails::UserInvited(UserInvited { target_user_id, role: role.clone() }),
        EventDetails::UserJoined(UserJoined { target_user_id }),
        EventDetails::UserDeleted(UserDeleted { target_user_id, role: role.clone() }),
        EventDetails::UserRoleChanged(UserRoleChanged { target_user_id, role: role.clone(), old_role: role.clone() }),
        EventDetails::UserPasswordReset(UserPasswordReset { cause: UserPasswordResetCause::Forced, target_user_id }),
        EventDetails::RoleCreated(RoleCreated { role: role.clone() }),
        EventDetails::RoleRenamed(RoleRenamed { role: role.clone(), old_name: "dev".to_owned() }),
        EventDetails::RolePermissionsChanged(RolePermissionsChanged { role: role.clone(), permission_types: vec![], old_permission_types: vec![] }),
        EventDetails::RoleDeleted(RoleDeleted { role }),
        EventDetails::AccessDenied(AccessDenied { operation: Operation::DeleteBranch, permission_types: vec![], count: 1 }),
    ]
}

/// One of each type of event about a service user or its tokens.
fn service_user_events() -> Vec<EventDetails> {
    let service_user = EventServiceUser { id: UserId::new(&Timestamp::now()), name: ServiceName::try_new("jenkins").unwrap() };
    let service_token = EventServiceToken { id: ServiceTokenId::new(&Timestamp::now()), name: ServiceName::try_new("nightly").unwrap() };
    let role = EventRole { id: RoleId::DEVELOPER, name: "developer".to_owned() };
    vec![
        EventDetails::ServiceUserCreated(ServiceUserCreated { service_user: service_user.clone(), role: role.clone() }),
        EventDetails::ServiceUserRoleChanged(ServiceUserRoleChanged { service_user: service_user.clone(), role: role.clone(), old_role: role.clone() }),
        EventDetails::ServiceUserDeleted(ServiceUserDeleted { service_user: service_user.clone(), role: role.clone() }),
        EventDetails::ServiceTokenCreated(ServiceTokenCreated { service_token: service_token.clone(), service_user: service_user.clone(), expires_at: None }),
        EventDetails::ServiceTokenRevoked(ServiceTokenRevoked { service_token, service_user }),
    ]
}

fn renamed(old: &str, new: &str) -> EventDetails {
    EventDetails::BranchRenamed(BranchRenamed { branch: branch(new), old_full_name: old.to_owned() })
}

#[test]
fn only_the_chosen_types_are_sent() {
    let events = [events_on("main"), lock_rule_events("main"), user_and_role_events(), service_user_events()].concat();
    let types = events.iter().map(EventDetails::event_type).collect::<Vec<_>>();
    assert_eq!(types, enum_iterator::all::<EventType>().collect::<Vec<_>>(), "one of each type");

    for chosen in &types {
        let filter = filter(&[*chosen], &[]).unwrap();
        for event in &events {
            assert_eq!(filter.matches(event), event.event_type() == *chosen, "{chosen}: {event:?}");
        }
    }

    let filter = filter(&[EventType::CommitCreated, EventType::BranchDeleted], &[]).unwrap();
    let sent = events.iter().filter(|event| filter.matches(event)).map(EventDetails::event_type).collect::<Vec<_>>();
    assert_eq!(sent, [EventType::CommitCreated, EventType::BranchDeleted]);
}

/// Patterns match the full name, as a lock rule's excluded branches do.
#[test]
fn branch_patterns_choose_the_branches() {
    for (patterns, name, expected) in [
        (&[][..], "main/feature", true),
        (&["main"], "main", true),
        (&["main"], "main/feature", false),
        (&["feature"], "main/feature", false),
        (&["main"], "Main", false),
        (&["main/*"], "main", false),
        (&["main/*"], "main/feature", true),
        (&["main/*"], "main/feature/fix", false),
        (&["main/**"], "main/feature/fix", true),
        (&["main", "main/releases/*"], "main", true),
        (&["main", "main/releases/*"], "main/releases/1.0", true),
        (&["main", "main/releases/*"], "main/feature", false),
    ] {
        let filter = on_branches(patterns);
        for event in events_on(name) {
            assert_eq!(filter.matches(&event), expected, "{patterns:?}: {event:?}");
        }
    }
}

#[test]
fn both_the_type_and_the_branch_have_to_match() {
    let filter = filter(&[EventType::CommitCreated], &["main"]).unwrap();
    let sent = |name| events_on(name).iter().filter(|event| filter.matches(event)).map(EventDetails::event_type).collect::<Vec<_>>();
    assert_eq!(sent("main"), [EventType::CommitCreated]);
    assert_eq!(sent("main/feature"), []);
}

/// So a webhook hears of a branch that stops matching its patterns, as well as one that starts to.
#[test]
fn a_renamed_branch_matches_by_either_name() {
    let filter = on_branches(&["main/releases/*"]);
    assert!(filter.matches(&renamed("main/releases/1.0", "main/releases/old")));
    assert!(filter.matches(&renamed("main/releases/1.0", "main/old")));
    assert!(filter.matches(&renamed("main/next", "main/releases/1.0")));
    assert!(!filter.matches(&renamed("main/next", "main/old")));
}

/// One request can release locks held on several branches.
#[test]
fn released_locks_match_by_any_of_their_branches() {
    let released = EventDetails::LockReleased(LockReleased { cause: LockReleasedCause::Released, lock_ids: vec![], holder_branches: vec![branch("main"), branch("main/feature")] });
    assert!(on_branches(&["main"]).matches(&released));
    assert!(on_branches(&["main/feature"]).matches(&released));
    assert!(!on_branches(&["main/other"]).matches(&released));
}

/// It's the new branch that has to match, not the one it was made from.
#[test]
fn a_new_branchs_parent_is_not_matched() {
    let filter = on_branches(&["parent"]);
    assert!(events_on("parent/feature").iter().all(|event| !filter.matches(event)));
}

#[test]
fn branch_patterns_do_not_hold_back_events_without_a_branch() {
    assert!(on_branches(&["main"]).matches_branch(&[]));
    assert!(on_branches(&[]).matches_branch(&[]));

    // A lock rule isn't about its destinations, so they aren't matched
    let filter = on_branches(&["main"]);
    assert!(lock_rule_events("main/other").iter().all(|event| filter.matches(event)));
    assert!(user_and_role_events().iter().all(|event| filter.matches(event)));
    assert!(service_user_events().iter().all(|event| filter.matches(event)));
}

/// The server checks patterns before saving them, so one like this was written to the database some other way.
#[test]
fn a_pattern_that_does_not_compile_is_an_error() {
    assert!(filter(&[EventType::CommitCreated], &["main", "main/["]).is_err());
}
