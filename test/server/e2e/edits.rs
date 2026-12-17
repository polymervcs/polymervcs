//! Commits and branches edited and deleted through the server, as other workspaces see it afterwards; the server's own
//! refusals, sent as a client that skips this client's checks would send them; and two workspaces committing from the
//! same commit.

use common::{
    client::{
        branch::{branch, branch_from_working_parent, delete_branch, delete_branch_name, rename_branch, rename_branch_name},
        commit::{delete_commit, edit_commit_message},
        findbranches::find_branches,
        findcommits::find_commits,
        lock::lock_files,
        merge::{apply_merge, merge_from_branch},
        switch::{switch, switch_to_branch_name},
    },
    db::{branch::BranchId, commit::CommitId, onetomany::branchparents::Parent},
    testing::{Tree, rp, sorted, workspace::disk_tree as files},
    workspace::op::undo::undo,
};
use reqwest::{Method, StatusCode};

use super::harness::{TestServer, commit_all, main_branch, pending_paths, working_parent, write_tree};

/// What `main` starts with.
fn base_tree() -> Tree {
    Tree::new()
        .file("readme.txt", "Read me")
        .file("src/main.rs", "fn main() {}")
        .file("src/old.rs", "// old")
        .file("art/hero.png", "hero v1")
}

/// Each commit's message, as the workspace at `dir` has them after syncing, by commit.
async fn messages(dir: &std::path::PathBuf) -> Result<Vec<(CommitId, String)>, anyhow::Error> {
    Ok(sorted(find_commits(dir).await?.into_iter().map(|commit| (commit.commit_id, commit.message))))
}

#[tokio::test]
async fn an_edited_commit_message_reaches_every_workspace() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    std::fs::write(first.join("readme.txt"), "Read me later")?;
    let later = commit_all(&first, "Later").await?;
    let second = server.workspace("second").await?;

    // An older commit, with a message of several lines
    let message = "Base, described better\n\nWith \"quotes\", a \\ and «non-ASCII»\r\nacross lines";
    edit_commit_message(&base, message, &first).await?;
    assert_eq!(server.commit(base).await?.message, message);
    assert_eq!(server.commit(later).await?.message, "Later");
    let expected = vec![(base, message.to_owned()), (later, "Later".to_owned())];
    assert_eq!(messages(&first).await?, expected);

    // Another workspace gets it, and stays where it was
    assert_eq!(messages(&second).await?, expected);
    assert_eq!(working_parent(&second).await?, Parent::Commit(later));
    assert_eq!(files(&second)?, base_tree().file("readme.txt", "Read me later"));

    // Even an empty one
    edit_commit_message(&later, "", &second).await?;
    assert_eq!(server.commit(later).await?.message, "");
    assert_eq!(messages(&first).await?, [(base, message.to_owned()), (later, String::new())]);
    Ok(())
}

#[tokio::test]
async fn the_latest_commit_deleted_moves_every_workspace_on_it_back() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    std::fs::write(first.join("readme.txt"), "Read me later")?;
    std::fs::remove_file(first.join("src/old.rs"))?;
    std::fs::write(first.join("new.txt"), "New")?;
    let later_tree = base_tree().file("readme.txt", "Read me later").without("src/old.rs").file("new.txt", "New");
    let later = commit_all(&first, "Later").await?;
    let second = server.workspace("second").await?;
    assert_eq!(files(&second)?, later_tree);

    // The workspace deleting it is moved back first
    delete_commit(&later, &first).await?;
    assert_eq!(server.find_commit(later).await?, None);
    assert_eq!(server.latest_commit(main).await?, Some(base));
    assert_eq!(working_parent(&first).await?, Parent::Commit(base));
    assert_eq!(files(&first)?, base_tree());
    assert_eq!(pending_paths(&first).await?, Vec::<String>::new());

    // Another on it is moved back by its next sync, keeping its files, which are now changes
    assert_eq!(messages(&second).await?, [(base, "Base".to_owned())]);
    assert_eq!(working_parent(&second).await?, Parent::Commit(base));
    assert_eq!(files(&second)?, later_tree);
    assert_eq!(pending_paths(&second).await?, ["new.txt", "readme.txt", "src/old.rs"]);
    undo(second.clone()).await?;
    assert_eq!(files(&second)?, base_tree());

    let third = server.workspace("third").await?;
    assert_eq!(working_parent(&third).await?, Parent::Commit(base));
    assert_eq!(files(&third)?, base_tree());

    // The commit before it can be committed on again, as a new commit
    std::fs::write(first.join("readme.txt"), "Read me again")?;
    let again = commit_all(&first, "Again").await?;
    assert_ne!(again, later, "A deleted commit's ID was given out again");
    assert_eq!(server.commit(again).await?.parent_commit_id, Some(base));
    switch(&Parent::Branch(main), &second).await?;
    assert_eq!(files(&second)?, base_tree().file("readme.txt", "Read me again"));
    Ok(())
}

#[tokio::test]
async fn the_server_refuses_to_delete_a_commit_it_has_to_keep() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;

    // A branch's commit merged into main
    branch(&Parent::Commit(base), "feature", &ws).await?;
    switch_to_branch_name("main/feature", &ws).await?;
    std::fs::write(ws.join("feature.txt"), "On feature")?;
    let on_feature = commit_all(&ws, "On feature").await?;
    switch(&Parent::Branch(main), &ws).await?;
    std::fs::write(ws.join("readme.txt"), "Read me on main")?;
    commit_all(&ws, "On main").await?;
    merge_from_branch(&"main/feature".to_owned(), &ws).await?;
    apply_merge(&ws).await?;
    let merged = commit_all(&ws, "Merge").await?;

    // A branch made from the merge, whose commit retains a lock, as it changes a file the rule locks toward main
    branch(&Parent::Commit(merged), "art", &ws).await?;
    switch_to_branch_name("main/art", &ws).await?;
    std::fs::write(ws.join("art/hero.png"), "hero on art")?;
    let on_art = commit_all(&ws, "On art").await?;
    assert_eq!(server.locks().await?.len(), 1, "The commit retained no lock");

    for (commit_id, reason) in [
        (base, "Only the latest commit on a branch can be deleted"),
        (merged, "This commit has branches created from it and cannot be deleted"),
        (on_feature, "This commit has been merged from and cannot be deleted"),
        (on_art, "File locks are retained by this commit, so they must be removed before it can be deleted"),
    ] {
        // This client checks first, so the request never reaches the server
        let err = delete_commit(&commit_id, &ws).await.expect_err("Deleted a commit the server keeps").to_string();
        assert_eq!(err, reason);
        let (status, text) = server.send(Method::DELETE, &["commit", &commit_id.to_string()]).await?;
        assert_eq!(status, StatusCode::CONFLICT, "{commit_id:?}: {text}");
        assert!(text.contains(reason), "{commit_id:?}: {text}");
        assert!(server.find_commit(commit_id).await?.is_some(), "The server deleted {commit_id:?}");
    }
    assert_eq!(working_parent(&ws).await?, Parent::Commit(on_art), "The workspace was moved off its commit");

    let (status, text) = server.send(Method::DELETE, &["commit", "99"]).await?;
    assert!(!status.is_success(), "Deleting a commit the server doesn't have gave {status}");
    assert!(text.contains("Commit CommitId(99) does not exist"), "{text}");
    Ok(())
}

#[tokio::test]
async fn the_server_refuses_to_delete_a_branch_it_has_to_keep() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;

    let feature = branch(&Parent::Commit(base), "feature", &ws).await?;
    switch(&Parent::Branch(feature), &ws).await?;
    std::fs::write(ws.join("feature.txt"), "On feature")?;
    commit_all(&ws, "On feature").await?;

    // Made from a branch with no commits, a branch is made from that branch
    let parent = branch(&Parent::Commit(base), "parent", &ws).await?;
    switch(&Parent::Branch(parent), &ws).await?;
    branch_from_working_parent("child", &ws).await?;

    let destination = branch(&Parent::Commit(base), "destination", &ws).await?;
    server.add_lock_rule("*.psd", &[destination]).await?;

    // A lock taken on a branch, toward main
    let held = branch(&Parent::Commit(base), "held", &ws).await?;
    server.add_lock_rule("*.png", &[main]).await?;
    switch(&Parent::Branch(held), &ws).await?;
    lock_files(&ws, vec![rp("art/hero.png")]).await?;
    let err = delete_branch(&held, &ws).await.expect_err("Deleted the workspace's branch").to_string();
    assert_eq!(err, "The workspace is on this branch, so switch to another branch before deleting it");
    switch(&Parent::Branch(main), &ws).await?;

    let names = ["main", "main/destination", "main/feature", "main/held", "main/parent", "main/parent/child"];
    assert_eq!(server.branch_names().await?, names);
    for (branch_id, reason) in [
        (main, "The root branch can't be deleted"),
        (feature, "This branch has commits and cannot be deleted"),
        (parent, "This branch has child branches and cannot be deleted"),
        (destination, "Lock rules apply to this branch, so it must be removed from them before it can be deleted"),
        (held, "Files are locked on or toward this branch, so their locks must be removed before it can be deleted"),
    ] {
        // This client checks first, so the request never reaches the server
        let err = delete_branch(&branch_id, &ws).await.expect_err("Deleted a branch the server keeps").to_string();
        assert_eq!(err, reason);
        let (status, text) = server.send(Method::DELETE, &["branch", &branch_id.to_string()]).await?;
        assert_eq!(status, StatusCode::CONFLICT, "{reason}: {text}");
        assert!(text.contains(reason), "{reason}: {text}");
    }
    assert_eq!(server.branch_names().await?, names);

    let (status, text) = server.send(Method::DELETE, &["branch", &BranchId::new(&jiff::Timestamp::now()).to_string()]).await?;
    assert!(!status.is_success(), "Deleting a branch the server doesn't have gave {status}");
    assert!(text.contains("does not exist"), "{text}");
    Ok(())
}

#[tokio::test]
async fn a_branch_deleted_from_one_workspace_moves_another_off_it() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    let spare = branch(&Parent::Commit(base), "spare", &first).await?;

    // Another workspace on it doesn't stop the server deleting it
    let second = server.workspace("second").await?;
    switch_to_branch_name("main/spare", &second).await?;
    delete_branch_name("main/spare", &first).await?;
    assert_eq!(server.branch_names().await?, ["main"]);

    // That one is moved back to the commit it was made from by its next sync, with nothing to record
    let names = find_branches(&second).await?.into_iter().map(|branch| branch.name);
    assert_eq!(sorted(names), ["main"]);
    assert_eq!(working_parent(&second).await?, Parent::Commit(base));
    assert_eq!(files(&second)?, base_tree());
    assert_eq!(pending_paths(&second).await?, Vec::<String>::new());

    // Gone, it can't be deleted again, by name or by the ID a workspace last saw
    let err = delete_branch_name("main/spare", &second).await.expect_err("Deleted a deleted branch").to_string();
    assert_eq!(err, "Branch main/spare not found");
    let err = delete_branch(&spare, &second).await.expect_err("Deleted a deleted branch").to_string();
    assert_eq!(err, "The branch no longer exists");

    // Deleted from another workspace since this one last synced
    let other = branch(&Parent::Commit(base), "other", &first).await?;
    delete_branch_name("main/other", &second).await?;
    let err = delete_branch(&other, &first).await.expect_err("Deleted a deleted branch").to_string();
    assert_eq!(err, "The branch no longer exists");

    // The name is free again
    branch(&Parent::Commit(base), "spare", &second).await?;
    assert_eq!(server.branch_names().await?, ["main", "main/spare"]);
    Ok(())
}

#[tokio::test]
async fn the_server_refuses_a_rename_it_cant_take() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &base_tree())?;
    let base = commit_all(&ws, "Base").await?;
    let fix = branch(&Parent::Commit(base), "fix", &ws).await?;
    let topic = branch(&Parent::Commit(base), "topic", &ws).await?;
    switch(&Parent::Branch(fix), &ws).await?;
    branch_from_working_parent("sub", &ws).await?;
    let names = ["main", "main/fix", "main/fix/sub", "main/topic"];

    for (name, reason) in [
        ("topic", "A branch with that name already exists under this parent"),
        ("a/b", "Branch names can't contain /"),
        ("", "Enter a branch name"),
    ] {
        let err = rename_branch(&fix, name, &ws).await.expect_err("Renamed to a name the server refuses").to_string();
        assert!(err.contains(reason), "{name:?}: {err}");
        let err = rename_branch_name("main/fix", name, &ws).await.expect_err("Renamed to a name the server refuses").to_string();
        assert!(err.contains(reason), "{name:?}: {err}");
        assert_eq!(server.branch_names().await?, names);
    }

    // Its own name, and a name taken only under another branch, are free
    rename_branch(&fix, "fix", &ws).await?;
    assert_eq!(server.branch_names().await?, names);
    rename_branch_name("main/fix/sub", "topic", &ws).await?;
    assert_eq!(server.branch_names().await?, ["main", "main/fix", "main/fix/topic", "main/topic"]);

    // A name freed by a rename can be taken
    rename_branch(&topic, "old topic", &ws).await?;
    rename_branch(&fix, "topic", &ws).await?;
    assert_eq!(server.branch_names().await?, ["main", "main/old topic", "main/topic", "main/topic/topic"]);
    Ok(())
}

const SAME_PARENT: &str = "A commit on this branch already has this parent. Commit from the branch's latest commit or create a new branch";

#[tokio::test]
async fn a_second_workspace_committing_from_the_same_commit_is_refused() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    let second = server.workspace("second").await?;

    std::fs::write(first.join("readme.txt"), "Read me, from first")?;
    let from_first = commit_all(&first, "From first").await?;

    // Even a change to another file
    std::fs::write(second.join("src/main.rs"), "fn main() { second() }")?;
    let err = commit_all(&second, "From second").await.expect_err("Committed beside another commit").to_string();
    assert_eq!(err, SAME_PARENT);
    assert_eq!(server.latest_commit(main).await?, Some(from_first));
    assert_eq!(working_parent(&second).await?, Parent::Commit(base));
    assert_eq!(pending_paths(&second).await?, ["src/main.rs"]);
    assert_eq!(files(&second)?, base_tree().file("src/main.rs", "fn main() { second() }"));

    // From the latest commit it goes on top
    undo(second.clone()).await?;
    switch(&Parent::Branch(main), &second).await?;
    std::fs::write(second.join("src/main.rs"), "fn main() { second() }")?;
    let from_second = commit_all(&second, "From second").await?;
    assert_eq!(server.commit(from_second).await?.parent_commit_id, Some(from_first));
    switch(&Parent::Branch(main), &first).await?;
    assert_eq!(files(&first)?, base_tree().file("readme.txt", "Read me, from first").file("src/main.rs", "fn main() { second() }"));
    Ok(())
}

#[tokio::test]
async fn two_workspaces_committing_from_the_same_commit_at_once_make_one_commit() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let first = server.workspace("first").await?;
    let main = main_branch(&first).await?;
    write_tree(&first, &base_tree())?;
    let base = commit_all(&first, "Base").await?;
    let second = server.workspace("second").await?;

    // Each may pass this client's check before either reaches the server, which refuses the later one itself
    std::fs::write(first.join("readme.txt"), "Read me, from first")?;
    std::fs::write(second.join("readme.txt"), "Read me, from second")?;
    let (from_first, from_second) = tokio::join!(commit_all(&first, "From first"), commit_all(&second, "From second"));
    let (committed, refused, refused_dir) = match (from_first, from_second) {
        (Ok(commit_id), Err(err)) => (commit_id, err, &second),
        (Err(err), Ok(commit_id)) => (commit_id, err, &first),
        (first, second) => panic!("Expected one commit and one refusal, got {first:?} and {second:?}"),
    };
    assert!(refused.to_string().contains(SAME_PARENT), "{refused}");
    assert_eq!(server.latest_commit(main).await?, Some(committed));
    assert_eq!(server.commit(committed).await?.parent_commit_id, Some(base));
    assert_eq!(working_parent(refused_dir).await?, Parent::Commit(base));
    assert_eq!(pending_paths(refused_dir).await?, ["readme.txt"]);
    Ok(())
}
