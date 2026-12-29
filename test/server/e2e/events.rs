//! What the server tells whoever's listening about commits made, edited and deleted through it: one event for each, with
//! who did it and what changed, and none for one it refuses.

use std::sync::Arc;

use common::{
    client::{
        branch::branch,
        commit::{delete_commit, edit_commit_message},
        merge::{apply_merge, merge_from_branch},
        sessionstore::load_session,
        switch::{switch, switch_to_branch_name},
    },
    db::{branch::BranchId, commit::{CommitId, DeletedCommit}, onetomany::branchparents::Parent, user::UserId},
    get_workspace,
    open_workspace_db,
    testing::Tree,
};
use reqwest::{Method, StatusCode};

use super::harness::{TestServer, commit_all, main_branch, write_tree};
use crate::events::{
    details::{commitcreated::CommitCreated, commitdeleted::CommitDeleted, commitmessageedited::CommitMessageEdited},
    event::Event,
    eventbranch::EventBranch,
    eventdetails::EventDetails,
};

fn base_tree() -> Tree {
    Tree::new().file("readme.txt", "Read me")
}

/// What `operation` gives, and the events the server published during it. Each is published before the server answers, so
/// none can come later.
async fn listening<T>(server: &TestServer, operation: impl Future<Output = T>) -> (T, Vec<Arc<Event>>) {
    let mut listener = server.events.subscribe();
    let result = operation.await;
    let mut events = Vec::new();
    while let Ok(event) = listener.try_recv() {
        events.push(event);
    }
    (result, events)
}

/// Checks `events` is one event, by `user_id`, at `revision`, with `details`.
#[track_caller]
fn assert_only(events: &[Arc<Event>], user_id: UserId, revision: u64, details: EventDetails) {
    let [event] = events else { panic!("Expected one event, got {events:?}") };
    assert_eq!(event.details, details);
    assert_eq!(event.user_id, Some(user_id));
    assert_eq!(event.revision, Some(revision));
}

#[track_caller]
fn assert_none(events: &[Arc<Event>]) {
    assert!(events.is_empty(), "Expected no events, got {events:?}");
}

async fn admin_id(server: &TestServer) -> Result<UserId, anyhow::Error> {
    Ok(load_session(&server.url).await?.expect("the admin is signed in").user.id)
}

fn main_event_branch(id: BranchId) -> EventBranch {
    EventBranch { id, name: "main".to_owned(), full_name: "main".to_owned() }
}

/// The revision the server deleted `commit_id` at.
async fn deleted_at(server: &TestServer, commit_id: CommitId) -> Result<u64, anyhow::Error> {
    let mut db = server.db.clone();
    Ok(DeletedCommit::filter_by_commit_id(commit_id).first().exec(&mut db).await?.expect("the commit was deleted").revision)
}

#[tokio::test]
async fn a_commit_publishes_its_branch_parent_and_workspace() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;

    // The first has no parent
    write_tree(&ws, &base_tree())?;
    let (base, events) = listening(&server, commit_all(&ws, "Base\n\nWith \"quotes\"")).await;
    let base = base?;
    assert_only(&events, admin, server.commit(base).await?.revision, EventDetails::CommitCreated(CommitCreated {
        commit_id: base,
        branch: main_event_branch(main),
        parent_commit_id: None,
        message: "Base\n\nWith \"quotes\"".to_owned(),
        workspace_name: "Workspace".to_owned(),
        merge_from: None,
    }));

    // One on a branch made from it, by someone else
    let feature = branch(&Parent::Commit(base), "feature", &ws).await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    switch_to_branch_name("main/feature", &theirs).await?;
    std::fs::write(theirs.join("feature.txt"), "On feature")?;
    // Every workspace is made with the same name, so this one gets its own, to check it's the one sent
    let mut workspace_db = open_workspace_db(&theirs).await?;
    let mut workspace = get_workspace(&mut workspace_db).await?;
    toasty::update!(workspace { name: "theirs" }).exec(&mut workspace_db).await?;
    drop(workspace_db);
    let (on_feature, events) = listening(&server, commit_all(&theirs, "On feature")).await;
    let on_feature = on_feature?;
    assert_only(&events, dev.user_id, server.commit(on_feature).await?.revision, EventDetails::CommitCreated(CommitCreated {
        commit_id: on_feature,
        branch: EventBranch { id: feature, name: "feature".to_owned(), full_name: "main/feature".to_owned() },
        parent_commit_id: Some(base),
        message: "On feature".to_owned(),
        workspace_name: "theirs".to_owned(),
        merge_from: None,
    }));
    Ok(())
}

#[tokio::test]
async fn a_merge_publishes_one_commit_naming_what_it_merged() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;
    branch(&Parent::Commit(base), "feature", &ws).await?;
    switch_to_branch_name("main/feature", &ws).await?;
    std::fs::write(ws.join("feature.txt"), "On feature")?;
    let on_feature = commit_all(&ws, "On feature").await?;
    switch(&Parent::Branch(main), &ws).await?;
    std::fs::write(ws.join("readme.txt"), "Read me on main")?;
    let on_main = commit_all(&ws, "On main").await?;

    // Merging is the client's until it's committed
    let (merged, events) = listening(&server, async {
        merge_from_branch(&"main/feature".to_owned(), &ws).await?;
        apply_merge(&ws).await
    }).await;
    merged?;
    assert_none(&events);

    let (merge, events) = listening(&server, commit_all(&ws, "Merge")).await;
    let merge = merge?;
    assert_only(&events, admin, server.commit(merge).await?.revision, EventDetails::CommitCreated(CommitCreated {
        commit_id: merge,
        branch: main_event_branch(main),
        parent_commit_id: Some(on_main),
        message: "Merge".to_owned(),
        workspace_name: "Workspace".to_owned(),
        merge_from: Some(on_feature),
    }));
    Ok(())
}

/// The admin edits and deletes a developer's commit, so who did it isn't who made it.
#[tokio::test]
async fn an_edited_and_deleted_commit_publishes_who_did_it_and_what_it_was() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let admins = server.workspace("admins").await?;
    let main = main_branch(&admins).await?;
    write_tree(&admins, &base_tree())?;
    commit_all(&admins, "Base").await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    std::fs::write(theirs.join("dev.txt"), "By dev")?;
    let by_dev = commit_all(&theirs, "By dev").await?;

    let (edited, events) = listening(&server, edit_commit_message(&by_dev, "By dev, edited", &admins)).await;
    edited?;
    assert_only(&events, admin, server.commit(by_dev).await?.revision, EventDetails::CommitMessageEdited(CommitMessageEdited {
        commit_id: by_dev,
        branch: main_event_branch(main),
        old_message: "By dev".to_owned(),
        new_message: "By dev, edited".to_owned(),
    }));

    let (deleted, events) = listening(&server, delete_commit(&by_dev, &admins)).await;
    deleted?;
    assert_only(&events, admin, deleted_at(&server, by_dev).await?, EventDetails::CommitDeleted(CommitDeleted {
        commit_id: by_dev,
        branch: main_event_branch(main),
        message: "By dev, edited".to_owned(),
        author_id: dev.user_id,
    }));
    Ok(())
}

#[tokio::test]
async fn a_refused_edit_or_delete_publishes_nothing() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admins = server.workspace("admins").await?;
    write_tree(&admins, &base_tree())?;
    let base = commit_all(&admins, "Base").await?;
    std::fs::write(admins.join("later.txt"), "Later")?;
    let later = commit_all(&admins, "Later").await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;

    // Someone else's commit
    let (edited, events) = listening(&server, edit_commit_message(&later, "By dev", &theirs)).await;
    edited.expect_err("Edited the admin's commit");
    assert_none(&events);
    let (deleted, events) = listening(&server, delete_commit(&later, &theirs)).await;
    deleted.expect_err("Deleted the admin's commit");
    assert_none(&events);

    // One the server has to keep, which this client wouldn't ask it to delete
    let (response, events) = listening(&server, server.send(Method::DELETE, &["commit", &base.to_string()])).await;
    assert_eq!(response?.0, StatusCode::CONFLICT);
    assert_none(&events);

    // One it doesn't have
    let (edited, events) = listening(&server, edit_commit_message(&CommitId(99), "Edited", &admins)).await;
    edited.expect_err("Edited a commit the server doesn't have");
    assert_none(&events);
    let (response, events) = listening(&server, server.send(Method::DELETE, &["commit", "99"])).await;
    assert!(!response?.0.is_success(), "Deleted a commit the server doesn't have");
    assert_none(&events);
    Ok(())
}
