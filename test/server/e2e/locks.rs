//! File locks through the server: taken, seen from another workspace and released; lock rules the admin changes on
//! the server after a workspace last synced; a lock someone else holds refusing a lock and a commit; and a lock
//! committed on a branch other than its destination, kept (retained) until that branch is merged into it.

use std::path::Path;

use common::{
    client::{
        branch::branch_from_working_parent,
        lock::{auto_lock, find_locks, find_locks_for_paths, lock_files, release_locks, undo_releasing_locks},
        merge::{apply_merge, merge_from_branch},
        switch::switch_to_branch_name,
    },
    db::{
        branch::BranchId,
        commit::CommitId,
        lock::{Lock, LockId, LockType},
        user::UserId,
    },
    get_workspace,
    open_workspace_db,
    testing::{Tree, rp},
    workspace::op::{pending::refresh_pending, renameworkspace::rename_workspace, undo::undo},
};

use super::harness::{TestServer, branch_named, commit_all, main_branch, pending_paths, write_tree};

/// Two files a `*.png` rule covers, and one it doesn't.
fn art_tree() -> Tree {
    Tree::new()
        .file("art/hero.png", "hero v1")
        .file("art/logo.png", "logo v1")
        .file("readme.txt", "Read me")
}

/// The user the workspace at `dir` belongs to.
async fn user_of(dir: &Path) -> Result<UserId, anyhow::Error> {
    Ok(get_workspace(&mut open_workspace_db(dir).await?).await?.user_id)
}

/// The server's locks, each as its path, type, destination, holder branch, holder commit and user, by path.
async fn locks(server: &TestServer) -> Result<Vec<(String, LockType, BranchId, BranchId, Option<CommitId>, UserId)>, anyhow::Error> {
    Ok(server.locks().await?.into_iter()
        .map(|lock: Lock| (lock.file_path.to_string(), lock.lock_type, lock.destination_branch_id, lock.holder_branch_id, lock.holder_commit_id, lock.user_id))
        .collect())
}

/// The ID of the server's lock on `path`, failing unless there's one.
async fn lock_id(server: &TestServer, path: &str) -> Result<LockId, anyhow::Error> {
    server.locks().await?.into_iter()
        .find(|lock| lock.file_path == rp(path))
        .map(|lock| lock.lock_id)
        .ok_or_else(|| anyhow::anyhow!("The server has no lock on {path}"))
}

/// Writes `contents` to `path` in the workspace at `dir` and records the change, as the GUI's watcher would before
/// locking it.
async fn change(dir: &Path, path: &str, contents: &str) -> Result<(), anyhow::Error> {
    std::fs::write(dir.join(path), contents)?;
    refresh_pending(dir).await?;
    Ok(())
}

const LOCKED_BY_ADMIN: &str = "art/hero.png is locked by someone else";

#[tokio::test]
async fn a_lock_is_taken_seen_from_another_workspace_and_released() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    let admin = user_of(&first).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&first, &art_tree())?;
    commit_all(&first, "Art").await?;
    let second = server.workspace("second").await?;

    let lock_ids = lock_files(&first, vec![rp("art/hero.png")]).await?;
    assert_eq!(locks(&server).await?, [("art/hero.png".to_owned(), LockType::Locked, main, main, None, admin)]);
    assert_eq!(lock_ids, [lock_id(&server, "art/hero.png").await?]);

    // The workspace that took it synced it, and another finds it through the server
    let found = find_locks_for_paths(&first, vec![rp("art/hero.png")]).await?;
    assert_eq!(found.into_iter().map(|lock| lock.lock_id).collect::<Vec<_>>(), lock_ids);
    let seen = find_locks(&second).await?;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].lock.lock_id, lock_ids[0]);
    assert_eq!((seen[0].destination_full_branch_name.as_str(), seen[0].holder_full_branch_name.as_str()), ("main", "main"));

    // A request with a path no rule covers locks nothing, not even the paths a rule does cover
    let err = lock_files(&first, vec![rp("art/logo.png"), rp("readme.txt")]).await.expect_err("Locked readme.txt").to_string();
    assert_eq!(err, "No lock rule covers readme.txt on main");
    assert_eq!(server.locks().await?.len(), 1, "A refused request locked something");

    release_locks(&first, lock_ids.clone(), false).await?;
    assert_eq!(locks(&server).await?, []);
    assert!(find_locks(&first).await?.is_empty());
    assert!(find_locks(&second).await?.is_empty());

    let err = release_locks(&first, lock_ids, false).await.expect_err("Released a lock twice").to_string();
    assert_eq!(err, "One of the locks no longer exists");
    Ok(())
}

#[tokio::test]
async fn undoing_in_one_workspace_keeps_the_locks_of_the_users_other_workspace() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&first, &art_tree())?;
    commit_all(&first, "Art").await?;
    let second = server.workspace("second").await?;

    change(&first, "art/hero.png", "hero v2").await?;
    let lock_ids = lock_files(&first, vec![rp("art/hero.png")]).await?;

    // Named alike, they're still two workspaces, and the first's lock is still its own under another name
    rename_workspace(&first, "shared").await?;
    rename_workspace(&second, "shared").await?;

    // The second workspace has synced the lock, and changed the same file without taking it
    assert_eq!(find_locks(&second).await?.len(), 1);
    change(&second, "art/hero.png", "hero v3").await?;
    undo_releasing_locks(second.clone()).await?;
    assert_eq!(pending_paths(&second).await?, Vec::<String>::new());
    assert_eq!(server.locks().await?.into_iter().map(|lock| lock.lock_id).collect::<Vec<_>>(), lock_ids, "Undoing in the second workspace released the first's lock");

    // Undoing in the workspace that took it releases it, whatever it's called by then
    rename_workspace(&first, "renamed").await?;
    undo_releasing_locks(first.clone()).await?;
    assert_eq!(locks(&server).await?, []);
    Ok(())
}

#[tokio::test]
async fn a_lock_rule_edited_since_the_last_sync_is_followed() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    let lock_rule = server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&ws, &art_tree().file("art/cover.psd", "cover v1"))?;
    commit_all(&ws, "Art").await?;

    // The workspace synced `*.png` when it committed; the server now locks `*.psd` instead
    server.edit_lock_rule(&lock_rule, "*.psd", &[main]).await?;
    change(&ws, "art/hero.png", "hero v2").await?;
    change(&ws, "art/cover.psd", "cover v2").await?;

    // By the workspace's copy hero.png needs a lock, so the server is asked, and by its rules only cover.psd does
    let refused = auto_lock(&ws, vec![rp("art/hero.png"), rp("art/cover.psd")]).await?;
    assert_eq!(refused, []);
    assert_eq!(locks(&server).await?.into_iter().map(|lock| lock.0).collect::<Vec<_>>(), ["art/cover.psd"]);

    // Asked for by name, the server's rules decide
    let err = lock_files(&ws, vec![rp("art/hero.png")]).await.expect_err("Locked a file no rule covers now").to_string();
    assert_eq!(err, "No lock rule covers art/hero.png on main");
    Ok(())
}

#[tokio::test]
async fn a_lock_rule_added_since_the_last_sync_is_only_followed_once_synced() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    write_tree(&ws, &art_tree())?;
    commit_all(&ws, "Art").await?;

    server.add_lock_rule("*.png", &[main]).await?;
    change(&ws, "art/hero.png", "hero v2").await?;

    // The workspace's copy has no rules, so nothing is asked and nothing locked
    assert_eq!(auto_lock(&ws, vec![rp("art/hero.png")]).await?, []);
    assert_eq!(locks(&server).await?, []);

    // Once anything syncs, it's locked
    assert!(find_locks(&ws).await?.is_empty());
    assert_eq!(auto_lock(&ws, vec![rp("art/hero.png")]).await?, []);
    assert_eq!(locks(&server).await?.into_iter().map(|lock| lock.0).collect::<Vec<_>>(), ["art/hero.png"]);
    Ok(())
}

#[tokio::test]
async fn a_lock_someone_else_holds_refuses_their_lock_and_commit() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&first, &art_tree())?;
    let base = commit_all(&first, "Art").await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    assert_eq!(user_of(&theirs).await?, dev.user_id);

    let lock_ids = lock_files(&first, vec![rp("art/hero.png")]).await?;

    // Their lock is refused, by name and by `auto_lock`, which gives the reason back
    let err = lock_files(&theirs, vec![rp("art/hero.png")]).await.expect_err("Locked another's lock").to_string();
    assert_eq!(err, LOCKED_BY_ADMIN);
    change(&theirs, "art/hero.png", "hero by dev").await?;
    change(&theirs, "art/logo.png", "logo by dev").await?;
    let refused = auto_lock(&theirs, vec![rp("art/hero.png"), rp("art/logo.png")]).await?;
    assert_eq!(refused, [(rp("art/hero.png"), LOCKED_BY_ADMIN.to_owned())]);
    let logo_lock = lock_id(&server, "art/logo.png").await?;

    // So is their commit, leaving main and their changes as they were
    let err = commit_all(&theirs, "By dev").await.expect_err("Committed a file another has locked").to_string();
    assert_eq!(err, LOCKED_BY_ADMIN);
    assert_eq!(server.latest_commit(main).await?, Some(base));
    assert_eq!(pending_paths(&theirs).await?, ["art/hero.png", "art/logo.png"]);

    // A developer can only release their own locks
    let err = release_locks(&theirs, lock_ids.clone(), false).await.expect_err("Released another's lock").to_string();
    assert_eq!(err, "You do not have permission to do that");
    assert_eq!(server.locks().await?.len(), 2);

    // They undo their changes and release theirs
    undo(theirs.clone()).await?;
    assert_eq!(pending_paths(&theirs).await?, Vec::<String>::new());
    release_locks(&theirs, vec![logo_lock], false).await?;

    // A commit to the lock's destination ends it
    std::fs::write(first.join("art/hero.png"), "hero v2")?;
    let second = commit_all(&first, "Hero v2").await?;
    assert_eq!(locks(&server).await?, []);

    // From the commit before, it can't be locked: there's a newer version
    let err = lock_files(&theirs, vec![rp("art/hero.png")]).await.expect_err("Locked an old version").to_string();
    assert_eq!(err, "art/hero.png can only be changed from its latest version, which is on main");
    assert_eq!(locks(&server).await?, []);

    // From the latest it can, and their commit ends it in turn
    switch_to_branch_name("main", &theirs).await?;
    lock_files(&theirs, vec![rp("art/hero.png")]).await?;
    assert_eq!(locks(&server).await?, [("art/hero.png".to_owned(), LockType::Locked, main, main, None, dev.user_id)]);
    let err = lock_files(&first, vec![rp("art/hero.png")]).await.expect_err("Locked the developer's lock").to_string();
    assert_eq!(err, "art/hero.png is locked by someone else");
    std::fs::write(theirs.join("art/hero.png"), "hero v3")?;
    let third = commit_all(&theirs, "Hero v3").await?;
    assert_eq!(server.commit(third).await?.parent_commit_id, Some(second));
    assert_eq!(locks(&server).await?, []);
    Ok(())
}

#[tokio::test]
async fn a_lock_committed_on_another_branch_is_retained_until_merged() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    let admin = user_of(&first).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&first, &art_tree())?;
    let base = commit_all(&first, "Art").await?;
    branch_from_working_parent("feature", &first).await?;
    let feature = branch_named(&first, "feature").await?;
    switch_to_branch_name("main/feature", &first).await?;

    // Locked on the branch, toward main
    let hero_lock = lock_files(&first, vec![rp("art/hero.png")]).await?;
    assert_eq!(locks(&server).await?, [("art/hero.png".to_owned(), LockType::Locked, main, feature, None, admin)]);

    // Committed there, it's retained by that commit, and a file changed with no lock gets a retained lock too
    std::fs::write(first.join("art/hero.png"), "hero on feature")?;
    std::fs::write(first.join("art/logo.png"), "logo on feature")?;
    let on_feature = commit_all(&first, "On feature").await?;
    let retained = |path: &str| (path.to_owned(), LockType::Retained, main, feature, Some(on_feature), admin);
    assert_eq!(locks(&server).await?, [retained("art/hero.png"), retained("art/logo.png")]);
    assert_eq!(lock_id(&server, "art/hero.png").await?, hero_lock[0], "The lock was replaced rather than kept");

    // Releasing a retained lock keeps it
    release_locks(&first, hero_lock.clone(), false).await?;
    assert_eq!(locks(&server).await?, [retained("art/hero.png"), retained("art/logo.png")]);

    // On main, someone else can't lock it or commit it, as main's version is older
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;
    let newer_on_feature = "art/hero.png can only be changed from its latest version, which is on main/feature";
    let err = lock_files(&theirs, vec![rp("art/hero.png")]).await.expect_err("Locked a retained file").to_string();
    assert_eq!(err, newer_on_feature);
    change(&theirs, "art/hero.png", "hero by dev").await?;
    let err = commit_all(&theirs, "By dev").await.expect_err("Committed a retained file").to_string();
    assert_eq!(err, newer_on_feature);
    assert_eq!(server.latest_commit(main).await?, Some(base));
    undo(theirs.clone()).await?;

    // A retained lock removed is gone, so main's version can be locked again, and that lock refuses the merge
    release_locks(&first, vec![lock_id(&server, "art/logo.png").await?], true).await?;
    assert_eq!(locks(&server).await?, [retained("art/hero.png")]);
    let logo_lock = lock_files(&theirs, vec![rp("art/logo.png")]).await?;
    switch_to_branch_name("main", &first).await?;
    merge_from_branch(&"main/feature".to_owned(), &first).await?;
    apply_merge(&first).await?;
    let err = commit_all(&first, "Merge").await.expect_err("Merged a file another has locked").to_string();
    assert_eq!(err, "art/logo.png is locked by someone else");
    assert_eq!(server.latest_commit(main).await?, Some(base));

    // Released, the merge goes through and ends the retained lock
    release_locks(&theirs, logo_lock, false).await?;
    let merged = commit_all(&first, "Merge").await?;
    assert_eq!(server.commit(merged).await?.merge_from_commit_id, Some(on_feature));
    assert_eq!(locks(&server).await?, []);

    // Main has the newer version now, which they can lock once they have it
    switch_to_branch_name("main", &theirs).await?;
    lock_files(&theirs, vec![rp("art/hero.png")]).await?;
    assert_eq!(locks(&server).await?, [("art/hero.png".to_owned(), LockType::Locked, main, main, None, dev.user_id)]);
    Ok(())
}
