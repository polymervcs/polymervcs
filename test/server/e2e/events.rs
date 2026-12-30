//! What the server tells whoever's listening about commits, branches and lock rules made, changed and deleted through it,
//! and locks taken, retained and released: one event for each, with who did it and what changed, and none for one it
//! refuses.

use std::{path::Path, sync::Arc};

use common::{
    auth::permission::PermissionType,
    client::{
        branch::{branch, delete_branch, rename_branch},
        commit::{delete_commit, edit_commit_message},
        lock::{lock_files, release_locks},
        merge::{apply_merge, merge_from_branch},
        sessionstore::load_session,
        switch::{switch, switch_to_branch_name},
    },
    db::{branch::{Branch, BranchId, DeletedBranch}, commit::{CommitId, DeletedCommit}, lock::LockId, lockrule::LockRuleId, onetomany::branchparents::Parent, user::UserId, workspaceid::WorkspaceId},
    get_workspace,
    open_workspace_db,
    testing::{Tree, rp},
};
use reqwest::{Method, StatusCode};
use serde_json::json;

use super::harness::{TestServer, branch_named, commit_all, main_branch, write_tree};
use crate::events::{
    details::{
        branchcreated::BranchCreated,
        branchdeleted::BranchDeleted,
        branchrenamed::BranchRenamed,
        commitcreated::CommitCreated,
        commitdeleted::CommitDeleted,
        commitmessageedited::CommitMessageEdited,
        lockacquired::LockAcquired,
        lockreleased::LockReleased,
        lockretained::LockRetained,
        lockrulecreated::LockRuleCreated,
        lockruledeleted::LockRuleDeleted,
        lockruleupdated::LockRuleUpdated,
    },
    event::Event,
    eventbranch::EventBranch,
    eventdetails::EventDetails,
    lockreleasedcause::LockReleasedCause,
    lockretainedcause::LockRetainedCause,
};

fn base_tree() -> Tree {
    Tree::new().file("readme.txt", "Read me")
}

/// What `operation` gives, and the events the server published during it. Each is published before the server answers, so
/// none can come later.
pub(super) async fn listening<T>(server: &TestServer, operation: impl Future<Output = T>) -> (T, Vec<Arc<Event>>) {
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
pub(super) fn assert_none(events: &[Arc<Event>]) {
    assert!(events.is_empty(), "Expected no events, got {events:?}");
}

pub(super) async fn admin_id(server: &TestServer) -> Result<UserId, anyhow::Error> {
    Ok(load_session(&server.url).await?.expect("the admin is signed in").user.id)
}

async fn workspace_id(dir: &Path) -> Result<WorkspaceId, anyhow::Error> {
    Ok(get_workspace(&mut open_workspace_db(dir).await?).await?.workspace_id)
}

fn main_event_branch(id: BranchId) -> EventBranch {
    EventBranch { id, name: "main".to_owned(), full_name: "main".to_owned() }
}

/// The branch `id`, whose own name is the last in `full_name`.
fn event_branch(id: BranchId, full_name: &str) -> EventBranch {
    let name = full_name.rsplit('/').next().unwrap_or(full_name);
    EventBranch { id, name: name.to_owned(), full_name: full_name.to_owned() }
}

/// The revision the server last changed `branch_id` at.
async fn branch_revision(server: &TestServer, branch_id: BranchId) -> Result<u64, anyhow::Error> {
    let mut db = server.db.clone();
    Ok(Branch::filter_by_branch_id(branch_id).first().exec(&mut db).await?.expect("the server has the branch").revision)
}

/// The revision the server deleted `branch_id` at.
async fn branch_deleted_at(server: &TestServer, branch_id: BranchId) -> Result<u64, anyhow::Error> {
    let mut db = server.db.clone();
    Ok(DeletedBranch::filter_by_branch_id(branch_id).first().exec(&mut db).await?.expect("the branch was deleted").revision)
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
        workspace_id: workspace_id(&ws).await?,
        merge_from: None,
    }));

    // One on a branch made from it, by someone else
    let feature = branch(&Parent::Commit(base), "feature", &ws).await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    switch_to_branch_name("main/feature", &theirs).await?;
    std::fs::write(theirs.join("feature.txt"), "On feature")?;
    let (on_feature, events) = listening(&server, commit_all(&theirs, "On feature")).await;
    let on_feature = on_feature?;
    assert_only(&events, dev.user_id, server.commit(on_feature).await?.revision, EventDetails::CommitCreated(CommitCreated {
        commit_id: on_feature,
        branch: EventBranch { id: feature, name: "feature".to_owned(), full_name: "main/feature".to_owned() },
        parent_commit_id: Some(base),
        message: "On feature".to_owned(),
        workspace_id: workspace_id(&theirs).await?,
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
        workspace_id: workspace_id(&ws).await?,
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

#[tokio::test]
async fn a_new_branch_publishes_what_it_was_made_from() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;
    std::fs::write(ws.join("later.txt"), "Later")?;
    commit_all(&ws, "Later").await?;

    // From a commit, which isn't its branch's latest
    let (feature, events) = listening(&server, branch(&Parent::Commit(base), "feature", &ws)).await;
    let feature = feature?;
    assert_only(&events, admin, branch_revision(&server, feature).await?, EventDetails::BranchCreated(BranchCreated {
        branch: event_branch(feature, "main/feature"),
        parent_branch: main_event_branch(main),
        parent_commit_id: Some(base),
    }));

    // From a branch with no commits, by someone else
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    let (nested, events) = listening(&server, branch(&Parent::Branch(feature), "nested", &theirs)).await;
    let nested = nested?;
    assert_only(&events, dev.user_id, branch_revision(&server, nested).await?, EventDetails::BranchCreated(BranchCreated {
        branch: event_branch(nested, "main/feature/nested"),
        parent_branch: event_branch(feature, "main/feature"),
        parent_commit_id: None,
    }));
    Ok(())
}

/// The admin renames and deletes a developer's branch, so who did it isn't who made it.
#[tokio::test]
async fn a_renamed_and_deleted_branch_publishes_who_did_it_and_what_it_was() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let admins = server.workspace("admins").await?;
    let main = main_branch(&admins).await?;
    write_tree(&admins, &base_tree())?;
    let base = commit_all(&admins, "Base").await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    let feature = branch(&Parent::Commit(base), "feature", &theirs).await?;
    let nested = branch(&Parent::Branch(feature), "nested", &theirs).await?;

    let (renamed, events) = listening(&server, rename_branch(&nested, "deep", &admins)).await;
    renamed?;
    assert_only(&events, admin, branch_revision(&server, nested).await?, EventDetails::BranchRenamed(BranchRenamed {
        branch: event_branch(nested, "main/feature/deep"),
        old_full_name: "main/feature/nested".to_owned(),
    }));

    // Its child's full name changes too, with no event of its own
    let (renamed, events) = listening(&server, rename_branch(&feature, "topic", &admins)).await;
    renamed?;
    assert_only(&events, admin, branch_revision(&server, feature).await?, EventDetails::BranchRenamed(BranchRenamed {
        branch: event_branch(feature, "main/topic"),
        old_full_name: "main/feature".to_owned(),
    }));

    // The root has no parent
    let (renamed, events) = listening(&server, rename_branch(&main, "trunk", &admins)).await;
    renamed?;
    assert_only(&events, admin, branch_revision(&server, main).await?, EventDetails::BranchRenamed(BranchRenamed {
        branch: event_branch(main, "trunk"),
        old_full_name: "main".to_owned(),
    }));

    let (deleted, events) = listening(&server, delete_branch(&nested, &admins)).await;
    deleted?;
    assert_only(&events, admin, branch_deleted_at(&server, nested).await?, EventDetails::BranchDeleted(BranchDeleted {
        branch: event_branch(nested, "trunk/topic/deep"),
        creator_id: dev.user_id,
    }));
    Ok(())
}

#[tokio::test]
async fn a_refused_branch_change_publishes_nothing() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admins = server.workspace("admins").await?;
    let main = main_branch(&admins).await?;
    write_tree(&admins, &base_tree())?;
    let base = commit_all(&admins, "Base").await?;
    let feature = branch(&Parent::Commit(base), "feature", &admins).await?;
    let other = branch(&Parent::Commit(base), "other", &admins).await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;

    // Someone else's branch
    let (renamed, events) = listening(&server, rename_branch(&feature, "dev's", &theirs)).await;
    renamed.expect_err("Renamed the admin's branch");
    assert_none(&events);
    let (deleted, events) = listening(&server, delete_branch(&feature, &theirs)).await;
    deleted.expect_err("Deleted the admin's branch");
    assert_none(&events);

    // A name that's taken
    let (created, events) = listening(&server, branch(&Parent::Commit(base), "feature", &admins)).await;
    created.expect_err("Made a second branch with the same name");
    assert_none(&events);
    let (renamed, events) = listening(&server, rename_branch(&other, "feature", &admins)).await;
    renamed.expect_err("Renamed to another branch's name");
    assert_none(&events);

    // One the server has to keep, which this client wouldn't ask it to delete
    let (response, events) = listening(&server, server.send(Method::DELETE, &["branch", &main.to_string()])).await;
    assert_eq!(response?.0, StatusCode::CONFLICT);
    assert_none(&events);

    // One it no longer has
    delete_branch(&other, &admins).await?;
    let (created, events) = listening(&server, branch(&Parent::Branch(other), "child", &admins)).await;
    created.expect_err("Made a branch from a deleted one");
    assert_none(&events);
    let (renamed, events) = listening(&server, rename_branch(&other, "renamed", &admins)).await;
    renamed.expect_err("Renamed a deleted branch");
    assert_none(&events);
    let (response, events) = listening(&server, server.send(Method::DELETE, &["branch", &other.to_string()])).await;
    assert!(!response?.0.is_success(), "Deleted a deleted branch");
    assert_none(&events);
    Ok(())
}

/// `lock_ids` in an order that doesn't depend on the one the server changed them in, which isn't fixed.
fn in_order(mut lock_ids: Vec<LockId>) -> Vec<LockId> {
    lock_ids.sort_by_key(|lock_id| lock_id.0);
    lock_ids
}

/// What `events` say, checking each is by `user_id` at the server's latest revision, with lock IDs [`in_order`].
async fn details_by(server: &TestServer, user_id: UserId, events: &[Arc<Event>]) -> Result<Vec<EventDetails>, anyhow::Error> {
    let revision = latest_revision(server).await?;
    Ok(events.iter().map(|event| {
        assert_eq!((event.user_id, event.revision), (Some(user_id), Some(revision)), "{event:?}");
        let mut details = event.details.clone();
        if let EventDetails::LockAcquired(LockAcquired { lock_ids, .. })
            | EventDetails::LockRetained(LockRetained { lock_ids, .. })
            | EventDetails::LockReleased(LockReleased { lock_ids, .. }) = &mut details {
            *lock_ids = in_order(std::mem::take(lock_ids));
        }
        details
    }).collect())
}

async fn latest_revision(server: &TestServer) -> Result<u64, anyhow::Error> {
    server.call(&server.url, Method::GET, &["revision"], "", None).await
}

async fn lock_id(server: &TestServer, path: &str) -> Result<LockId, anyhow::Error> {
    Ok(server.locks().await?.into_iter().find(|lock| lock.file_path == rp(path)).expect("the file is locked").lock_id)
}

fn art_tree() -> Tree {
    base_tree().file("hero.png", "hero v1").file("logo.png", "logo v1").file("cover.psd", "cover v1")
}

#[tokio::test]
async fn locking_files_publishes_the_locks_that_changed() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&first, &art_tree())?;
    commit_all(&first, "Art").await?;
    let second = server.workspace("second").await?;
    let acquired = |lock_ids: Vec<LockId>, workspace_id| EventDetails::LockAcquired(LockAcquired { lock_ids: in_order(lock_ids), holder_branch: main_event_branch(main), workspace_id });

    let (hero, events) = listening(&server, lock_files(&first, vec![rp("hero.png")])).await;
    let hero = hero?;
    assert_eq!(details_by(&server, admin, &events).await?, [acquired(hero.clone(), workspace_id(&first).await?)]);

    // Locked again, nothing changes
    let (again, events) = listening(&server, lock_files(&first, vec![rp("hero.png")])).await;
    assert_eq!(again?, hero);
    assert_none(&events);

    // With another file, only the other's lock is new
    let (both, events) = listening(&server, lock_files(&first, vec![rp("hero.png"), rp("logo.png")])).await;
    let both = both?;
    assert_eq!(both.len(), 2);
    let logo = lock_id(&server, "logo.png").await?;
    assert_eq!(details_by(&server, admin, &events).await?, [acquired(vec![logo], workspace_id(&first).await?)]);

    // From the user's other workspace, the locks move to it, in one event
    let (moved, events) = listening(&server, lock_files(&second, vec![rp("hero.png"), rp("logo.png")])).await;
    assert_eq!(in_order(moved?), in_order(both.clone()));
    assert_eq!(details_by(&server, admin, &events).await?, [acquired(both, workspace_id(&second).await?)]);

    // Refused, as no rule covers one of them
    let (refused, events) = listening(&server, lock_files(&first, vec![rp("hero.png"), rp("readme.txt")])).await;
    refused.expect_err("Locked a file no rule covers");
    assert_none(&events);
    Ok(())
}

/// The admin releases a developer's lock, so who did it isn't who held it.
#[tokio::test]
async fn releasing_locks_publishes_who_did_it_and_the_branches_that_held_them() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let admins = server.workspace("admins").await?;
    let main = main_branch(&admins).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&admins, &art_tree())?;
    let base = commit_all(&admins, "Art").await?;
    let feature = branch(&Parent::Commit(base), "feature", &admins).await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    switch_to_branch_name("main/feature", &theirs).await?;

    let hero = lock_files(&admins, vec![rp("hero.png")]).await?;
    let logo = lock_files(&theirs, vec![rp("logo.png")]).await?;

    // A developer can't release the admin's, so neither lock is released
    let both = [hero, logo].concat();
    let (refused, events) = listening(&server, release_locks(&theirs, both.clone(), false)).await;
    refused.expect_err("Released the admin's lock");
    assert_none(&events);

    let (released, events) = listening(&server, release_locks(&admins, both.clone(), false)).await;
    released?;
    assert_eq!(details_by(&server, admin, &events).await?, [EventDetails::LockReleased(LockReleased {
        cause: LockReleasedCause::Released,
        lock_ids: in_order(both.clone()),
        holder_branches: vec![main_event_branch(main), event_branch(feature, "main/feature")],
    })]);

    // They're gone
    let (released, events) = listening(&server, release_locks(&admins, both, false)).await;
    released.expect_err("Released locks twice");
    assert_none(&events);
    Ok(())
}

#[tokio::test]
async fn releasing_locks_a_commit_still_needs_publishes_that_they_are_retained() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&ws, &art_tree().file("icon.png", "icon v1"))?;
    let base = commit_all(&ws, "Art").await?;
    let feature = branch(&Parent::Commit(base), "feature", &ws).await?;
    switch_to_branch_name("main/feature", &ws).await?;
    std::fs::write(ws.join("hero.png"), "hero on feature")?;
    let hero_commit = commit_all(&ws, "Hero").await?;
    std::fs::write(ws.join("logo.png"), "logo on feature")?;
    commit_all(&ws, "Logo").await?;
    let hero = lock_id(&server, "hero.png").await?;
    let logo = lock_id(&server, "logo.png").await?;
    let on_feature = vec![event_branch(feature, "main/feature")];

    // Retained already
    let (released, events) = listening(&server, release_locks(&ws, vec![hero], false)).await;
    released?;
    assert_none(&events);

    // Locked again and released with one no commit needs, each gets its own event
    lock_files(&ws, vec![rp("hero.png")]).await?;
    let icon = lock_files(&ws, vec![rp("icon.png")]).await?;
    let (released, events) = listening(&server, release_locks(&ws, [vec![hero], icon.clone()].concat(), false)).await;
    released?;
    assert_eq!(details_by(&server, admin, &events).await?, [
        EventDetails::LockRetained(LockRetained {
            cause: LockRetainedCause::Released,
            lock_ids: vec![hero],
            holder_branches: on_feature.clone(),
            holder_commit_id: Some(hero_commit),
        }),
        EventDetails::LockReleased(LockReleased { cause: LockReleasedCause::Released, lock_ids: icon, holder_branches: on_feature.clone() }),
    ]);

    // Needed by two commits, neither is named
    let both = lock_files(&ws, vec![rp("hero.png"), rp("logo.png")]).await?;
    let (released, events) = listening(&server, release_locks(&ws, both, false)).await;
    released?;
    assert_eq!(details_by(&server, admin, &events).await?, [EventDetails::LockRetained(LockRetained {
        cause: LockRetainedCause::Released,
        lock_ids: in_order(vec![hero, logo]),
        holder_branches: on_feature.clone(),
        holder_commit_id: None,
    })]);

    // Removed, they're gone whatever needs them
    let (removed, events) = listening(&server, release_locks(&ws, vec![hero, logo], true)).await;
    removed?;
    assert_eq!(details_by(&server, admin, &events).await?, [EventDetails::LockReleased(LockReleased {
        cause: LockReleasedCause::Removed,
        lock_ids: in_order(vec![hero, logo]),
        holder_branches: on_feature,
    })]);
    Ok(())
}

/// This client doesn't ask the server to release none.
#[tokio::test]
async fn releasing_no_locks_is_refused_and_changes_nothing() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let revision = latest_revision(&server).await?;
    for action in ["release", "remove"] {
        let (response, events) = listening(&server, server.send_json(&server.url, Method::POST, &["locks", action], Some(json!({ "lock_ids": [] })))).await;
        let (status, text) = response?;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(text.contains("Choose at least one lock to release"), "{text}");
        assert_none(&events);
    }
    assert_eq!(latest_revision(&server).await?, revision);
    Ok(())
}

#[tokio::test]
async fn a_commit_publishes_the_locks_it_retains_and_releases_after_itself() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    write_tree(&ws, &art_tree())?;
    let base = commit_all(&ws, "Art").await?;
    branch(&Parent::Commit(base), "feature", &ws).await?;
    let feature = branch_named(&ws, "feature").await?;
    server.add_lock_rule("*.png", &[main]).await?;
    server.add_lock_rule("*.psd", &[feature]).await?;
    switch_to_branch_name("main/feature", &ws).await?;
    let created = async |commit_id, branch, parent, message: &str, merge_from| Ok::<_, anyhow::Error>(EventDetails::CommitCreated(CommitCreated {
        commit_id,
        branch,
        parent_commit_id: Some(parent),
        message: message.to_owned(),
        workspace_id: workspace_id(&ws).await?,
        merge_from,
    }));

    // Toward main, so retained until it's merged there: one lock taken before and one the commit makes. Toward feature, so
    // released.
    let hero = lock_files(&ws, vec![rp("hero.png")]).await?;
    let cover = lock_files(&ws, vec![rp("cover.psd")]).await?;
    std::fs::write(ws.join("hero.png"), "hero on feature")?;
    std::fs::write(ws.join("logo.png"), "logo on feature")?;
    std::fs::write(ws.join("cover.psd"), "cover on feature")?;
    let (on_feature, events) = listening(&server, commit_all(&ws, "On feature")).await;
    let on_feature = on_feature?;
    let retained = in_order(vec![hero[0], lock_id(&server, "logo.png").await?]);
    assert_eq!(details_by(&server, admin, &events).await?, [
        created(on_feature, event_branch(feature, "main/feature"), base, "On feature", None).await?,
        EventDetails::LockRetained(LockRetained {
            cause: LockRetainedCause::Committed,
            lock_ids: retained.clone(),
            holder_branches: vec![event_branch(feature, "main/feature")],
            holder_commit_id: Some(on_feature),
        }),
        EventDetails::LockReleased(LockReleased {
            cause: LockReleasedCause::Committed,
            lock_ids: cover,
            holder_branches: vec![event_branch(feature, "main/feature")],
        }),
    ]);

    // Merged, main has the files, and the branch that held the locks is the one named
    switch(&Parent::Branch(main), &ws).await?;
    merge_from_branch(&"main/feature".to_owned(), &ws).await?;
    apply_merge(&ws).await?;
    let (merge, events) = listening(&server, commit_all(&ws, "Merge")).await;
    let merge = merge?;
    assert_eq!(details_by(&server, admin, &events).await?, [
        created(merge, main_event_branch(main), base, "Merge", Some(on_feature)).await?,
        EventDetails::LockReleased(LockReleased {
            cause: LockReleasedCause::Committed,
            lock_ids: retained,
            holder_branches: vec![event_branch(feature, "main/feature")],
        }),
    ]);

    // Changing a file that has a rule but no lock, on its destination, there's none to release
    std::fs::write(ws.join("hero.png"), "hero on main")?;
    let (on_main, events) = listening(&server, commit_all(&ws, "On main")).await;
    let on_main = on_main?;
    assert_eq!(details_by(&server, admin, &events).await?, [created(on_main, main_event_branch(main), merge, "On main", None).await?]);

    // Refused, as someone else has it locked
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    lock_files(&theirs, vec![rp("hero.png")]).await?;
    std::fs::write(ws.join("hero.png"), "hero again")?;
    let (refused, events) = listening(&server, commit_all(&ws, "Again")).await;
    refused.expect_err("Committed a file someone else has locked");
    assert_none(&events);
    Ok(())
}

#[tokio::test]
async fn each_new_lock_rule_publishes_its_own_event() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    let feature = branch(&Parent::Branch(main), "feature", &ws).await?;

    // As they're stored, which isn't quite as they were sent
    let body = json!({
        "patterns": [" *.png ", "", "!icons/*.png"],
        "destinations": [feature, main, feature],
        "excluded_branches": ["main/experiments/*", " main/experiments/* ", "*/art/*"],
    });
    let (created, events) = listening(&server, server.call::<Vec<LockRuleId>>(&server.url, Method::POST, &["lockrules"], "", Some(body))).await;
    let created = created?;
    assert_eq!(created.len(), 2);
    let expected = |lock_rule_id, pattern: &str| EventDetails::LockRuleCreated(LockRuleCreated {
        lock_rule_id,
        pattern: pattern.to_owned(),
        destinations: vec![main_event_branch(main), event_branch(feature, "main/feature")],
        excluded_branches: vec!["main/experiments/*".to_owned(), "*/art/*".to_owned()],
    });
    assert_eq!(details_by(&server, admin, &events).await?, [expected(created[0], "*.png"), expected(created[1], "!icons/*.png")]);
    Ok(())
}

/// Someone other than the admin changes and deletes the admin's rule, so who did it isn't who made it.
#[tokio::test]
async fn a_changed_and_deleted_lock_rule_publishes_who_did_it_and_what_it_was() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    let feature = branch(&Parent::Branch(main), "feature", &ws).await?;
    let role = server.add_role("Keeper", &[PermissionType::LockRuleEdit]).await?;
    let keeper = server.add_user("keeper@example.com", role).await?;
    let body = json!({ "patterns": ["*.png"], "destinations": [main], "excluded_branches": ["main/experiments/*"] });
    let created = server.call::<Vec<LockRuleId>>(&server.url, Method::POST, &["lockrules"], "", Some(body)).await?;
    let lock_rule_id = created[0];

    let body = json!({ "lock_rule_id": lock_rule_id, "pattern": " *.psd ", "destinations": [feature], "excluded_branches": ["*/art/*"] });
    let (updated, events) = listening(&server, server.call::<serde_json::Value>(&keeper.url, Method::PATCH, &["lockrules"], "", Some(body))).await;
    updated?;
    assert_eq!(details_by(&server, keeper.user_id, &events).await?, [EventDetails::LockRuleUpdated(LockRuleUpdated {
        lock_rule_id,
        pattern: "*.psd".to_owned(),
        old_pattern: "*.png".to_owned(),
        destinations: vec![event_branch(feature, "main/feature")],
        old_destinations: vec![main_event_branch(main)],
        excluded_branches: vec!["*/art/*".to_owned()],
        old_excluded_branches: vec!["main/experiments/*".to_owned()],
    })]);

    let path = ["lockrules", &lock_rule_id.to_string()];
    let (deleted, events) = listening(&server, server.call::<serde_json::Value>(&keeper.url, Method::DELETE, &path, "", None)).await;
    deleted?;
    assert_eq!(details_by(&server, keeper.user_id, &events).await?, [EventDetails::LockRuleDeleted(LockRuleDeleted {
        lock_rule_id,
        pattern: "*.psd".to_owned(),
        destinations: vec![event_branch(feature, "main/feature")],
        excluded_branches: vec!["*/art/*".to_owned()],
    })]);
    Ok(())
}

#[tokio::test]
async fn a_refused_lock_rule_change_publishes_nothing() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    let gone = branch(&Parent::Branch(main), "gone", &ws).await?;
    delete_branch(&gone, &ws).await?;
    let dev = server.add_developer("dev@example.com").await?;
    let kept = server.add_lock_rule("*.png", &[main]).await?;
    let deleted = server.add_lock_rule("*.psd", &[main]).await?;
    server.call::<serde_json::Value>(&server.url, Method::DELETE, &["lockrules", &deleted.to_string()], "", None).await?;
    let revision = latest_revision(&server).await?;

    let new = |patterns: &[&str], destination| json!({ "patterns": patterns, "destinations": [destination], "excluded_branches": [] });
    let change = |lock_rule_id: LockRuleId, destination| json!({ "lock_rule_id": lock_rule_id, "pattern": "*.jpg", "destinations": [destination], "excluded_branches": [] });
    let kept_path = kept.to_string();
    let deleted_path = deleted.to_string();
    for (url, method, path, body, expected) in [
        // By someone who can't edit lock rules
        (&dev.url, Method::POST, vec!["lockrules"], Some(new(&["*.jpg"], main)), StatusCode::FORBIDDEN),
        (&dev.url, Method::PATCH, vec!["lockrules"], Some(change(kept, main)), StatusCode::FORBIDDEN),
        (&dev.url, Method::DELETE, vec!["lockrules", &kept_path], None, StatusCode::FORBIDDEN),
        // With one pattern that's fine and one that isn't
        (&server.url, Method::POST, vec!["lockrules"], Some(new(&["*.jpg", "["], main)), StatusCode::BAD_REQUEST),
        // Toward a branch that's been deleted
        (&server.url, Method::POST, vec!["lockrules"], Some(new(&["*.jpg"], gone)), StatusCode::BAD_REQUEST),
        (&server.url, Method::PATCH, vec!["lockrules"], Some(change(kept, gone)), StatusCode::BAD_REQUEST),
        // To a rule that's been deleted
        (&server.url, Method::PATCH, vec!["lockrules"], Some(change(deleted, main)), StatusCode::NOT_FOUND),
        (&server.url, Method::DELETE, vec!["lockrules", &deleted_path], None, StatusCode::NOT_FOUND),
    ] {
        let (response, events) = listening(&server, server.send_json(url, method.clone(), &path, body.clone())).await;
        let (status, text) = response?;
        assert_eq!(status, expected, "{method} {body:?}: {text}");
        assert_none(&events);
    }
    assert_eq!(latest_revision(&server).await?, revision);
    Ok(())
}
