//! The JSON receivers get for each event. Receivers are other people's programs, so a change here that isn't only a new
//! field or event type breaks them.

use common::db::commit::CommitId;
use serde_json::{Value, json};

use super::*;
use crate::events::{details::{branchcreated::BranchCreated, branchdeleted::BranchDeleted, branchrenamed::BranchRenamed, commitcreated::CommitCreated, commitdeleted::CommitDeleted, commitmessageedited::CommitMessageEdited}, eventbranch::EventBranch, testdetails::TestDetails};

const USER: &str = "01900000-0000-7000-8000-000000000001";
const AUTHOR: &str = "01900000-0000-7000-8000-000000000002";
const MAIN: &str = "01900000-0000-7000-8000-000000000003";
const FEATURE: &str = "01900000-0000-7000-8000-000000000004";
const EVENT: &str = "01900000-0000-7000-8000-000000000005";
const WORKSPACE: &str = "01900000-0000-7000-8000-000000000006";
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
