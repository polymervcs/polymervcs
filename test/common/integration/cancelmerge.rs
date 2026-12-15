//! `cancel_merge`, which gives up a merge, before or after `apply_merge`: it puts back on disk what each merged file
//! replaced (the workspace's committed file, or a local change kept in the merged file's `pre_merge`), puts back the
//! local changes as pending, and leaves the workspace with no merge. It refuses while a merged path has been changed
//! since the merge.
//!
//! Each merge starts from `TestWorkspace::merging`, which skips the server, with every blob already cached.

use common::{
    client::merge::{apply_merge, cancel_merge, resolve_conflicts},
    db::op::merge::ConflictResolution,
    testing::{TestWorkspace, Tree, rp},
    workspace::{
        activemerge::ActiveMerge,
        op::{addfile::add_file, changefile::change_file, deletefile::delete_file, pending::{refresh_pending, update_pending_file_to_be_committed}},
    },
};

use ConflictResolution::{KeepIncoming, KeepWorkspace};

/// Files and folders at three depths.
fn base_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .file("f.txt", "f")
}

/// The workspace's commit: the base tree and a file only it added, which the merge doesn't list.
fn workspace_tree() -> Tree {
    base_tree().file("w.txt", "w")
}

/// A workspace merging a commit that adds, changes and deletes files and folders, with nothing conflicting.
async fn merging_clean_changes() -> Result<TestWorkspace, anyhow::Error> {
    let incoming = base_tree()
        .file("n.txt", "n")
        .file("new/x.txt", "x")
        .dir("new/empty")
        .file("b/c.txt", "incoming")
        .without("f.txt")
        .without("b/d");
    let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
    Ok(ws)
}

/// The workspace's commit for a merge with conflicts: `a.txt` and `b/c.txt` changed, and a file only it added.
fn conflicting_workspace_tree() -> Tree {
    base_tree().file("a.txt", "workspace").file("b/c.txt", "workspace").file("w.txt", "w")
}

/// A workspace merging a commit that changes `a.txt` and `b/c.txt` differently, so both conflict, and adds `n.txt`.
async fn conflicting() -> Result<TestWorkspace, anyhow::Error> {
    let incoming = base_tree().file("a.txt", "incoming").file("b/c.txt", "incoming").file("n.txt", "n");
    let (ws, _) = TestWorkspace::merging(&base_tree(), &conflicting_workspace_tree(), &incoming).await?;
    Ok(ws)
}

async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    add_file(&ws.dir, &ws.path(path), rp(path)).await
}

async fn resolve(ws: &TestWorkspace, path: &str, resolution: ConflictResolution) -> Result<(), anyhow::Error> {
    resolve_conflicts(&ws.dir, &[rp(path)], resolution).await
}

async fn cancel_error(ws: &TestWorkspace) -> String {
    match cancel_merge(&ws.dir).await {
        Ok(()) => panic!("The merge was cancelled, not refused"),
        Err(err) => err.to_string(),
    }
}

/// Checks the workspace has no merge, with `disk` on disk and `pending` pending, and that `refresh_pending` finds the
/// disk as the pending changes describe it.
async fn assert_cancelled(ws: &TestWorkspace, disk: Tree, pending: &[&str]) -> Result<(), anyhow::Error> {
    assert_eq!(ws.active_merge().await?, None);
    assert_eq!(ws.disk_tree()?, disk);
    assert_eq!(ws.pending().await?, pending);
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
    Ok(())
}

mod refused {
    use super::*;

    /// Checks `cancel_merge` refuses with `message`, leaving the disk, the pending changes and the merge as they were.
    async fn assert_refused(ws: &TestWorkspace, message: &str) -> Result<(), anyhow::Error> {
        let (disk, pending, active_merge) = (ws.disk_tree()?, ws.pending().await?, ws.active_merge().await?);
        assert_eq!(cancel_error(ws).await, message);
        assert_eq!(ws.disk_tree()?, disk);
        assert_eq!(ws.pending().await?, pending);
        assert_eq!(ws.active_merge().await?, active_merge);
        Ok(())
    }

    fn changed_since(path: &str) -> String {
        format!("{path} has been changed since the merge, so undo that first")
    }

    #[tokio::test]
    async fn without_a_merge() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&base_tree()).await?;
        assert_refused(&ws, "No active merge").await
    }

    #[tokio::test]
    async fn once_it_has_been_cancelled() -> Result<(), anyhow::Error> {
        let ws = merging_clean_changes().await?;
        apply_merge(&ws.dir).await?;
        cancel_merge(&ws.dir).await?;
        assert_refused(&ws, "No active merge").await
    }

    #[tokio::test]
    async fn when_a_resolved_file_has_changed_since() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        ws.write("a.txt", "edited after")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        assert_refused(&ws, &changed_since("a.txt")).await
    }

    #[tokio::test]
    async fn when_a_merged_file_has_changed_since_the_merge_was_applied() -> Result<(), anyhow::Error> {
        let ws = merging_clean_changes().await?;
        apply_merge(&ws.dir).await?;
        ws.write("b/c.txt", "edited after")?;
        change_file(&ws.dir, &ws.path("b/c.txt")).await?;
        assert_eq!(ws.pending().await?, ["b/c.txt: Changed"]);
        assert_refused(&ws, &changed_since("b/c.txt")).await
    }

    #[tokio::test]
    async fn when_an_added_file_has_been_deleted_since() -> Result<(), anyhow::Error> {
        let ws = merging_clean_changes().await?;
        apply_merge(&ws.dir).await?;
        ws.remove("n.txt")?;
        delete_file(&ws.dir, &ws.path("n.txt")).await?;
        // A delete of what the merge added, so the merge commit wouldn't have it
        assert_eq!(ws.pending().await?, ["n.txt: Delete"]);
        assert_refused(&ws, &changed_since("n.txt")).await
    }

    #[tokio::test]
    async fn when_a_file_has_been_added_in_a_merged_folder_since() -> Result<(), anyhow::Error> {
        let ws = merging_clean_changes().await?;
        apply_merge(&ws.dir).await?;
        ws.write("new/y.txt", "y")?;
        add(&ws, "new/y.txt").await?;
        assert_eq!(ws.pending().await?, ["new/y.txt: Add"]);
        assert_refused(&ws, &changed_since("new/y.txt")).await
    }

    #[tokio::test]
    async fn when_a_folder_the_merge_deleted_has_been_made_again_since() -> Result<(), anyhow::Error> {
        let ws = merging_clean_changes().await?;
        apply_merge(&ws.dir).await?;
        ws.write("b/d/e.txt", "again")?;
        add(&ws, "b/d").await?;
        assert_eq!(ws.pending().await?, ["b/d/: Add", "b/d/e.txt: Add"]);
        assert_refused(&ws, &changed_since("b/d")).await
    }
}

/// Cancelled while the merge is being resolved: only the resolved conflicts are on disk.
mod before_applying {
    use super::*;

    #[tokio::test]
    async fn with_nothing_resolved() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree(), &[]).await
    }

    #[tokio::test]
    async fn each_side_kept_puts_back_the_workspaces_file() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        resolve(&ws, "b/c.txt", KeepWorkspace).await?;
        assert_eq!(ws.disk_tree()?, conflicting_workspace_tree().file("a.txt", "incoming"));
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree(), &[]).await
    }

    #[tokio::test]
    async fn puts_back_a_local_edit_replaced_by_the_incoming_file() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree().file("a.txt", "local"), &["a.txt: Changed"]).await
    }

    #[tokio::test]
    async fn puts_back_a_kept_local_edit_as_pending() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        assert!(ws.pending().await?.is_empty());
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree().file("a.txt", "local"), &["a.txt: Changed"]).await
    }

    #[tokio::test]
    async fn puts_back_a_kept_local_delete_as_pending() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.remove("a.txt")?;
        delete_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree().without("a.txt"), &["a.txt: Delete"]).await
    }

    #[tokio::test]
    async fn deletes_the_incoming_file_written_over_a_local_delete() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.remove("a.txt")?;
        delete_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        assert_eq!(ws.disk_tree()?, conflicting_workspace_tree().file("a.txt", "incoming"));
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree().without("a.txt"), &["a.txt: Delete"]).await
    }

    #[tokio::test]
    async fn keeps_a_local_edit_not_to_be_committed_as_such() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        update_pending_file_to_be_committed(&ws.dir, false, rp("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree().file("a.txt", "local"), &["a.txt: Changed (not to be committed)"]).await
    }

    #[tokio::test]
    async fn puts_back_an_empty_folder_made_locally() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.remove("a.txt")?;
        ws.mkdir("a.txt")?;
        refresh_pending(&ws.dir).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree().without("a.txt").dir("a.txt"), &["a.txt/: Changed"]).await
    }

    #[tokio::test]
    async fn pending_changes_elsewhere_are_kept() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.write("f.txt", "local")?;
        ws.write("b/new.txt", "new")?;
        ws.remove("w.txt")?;
        refresh_pending(&ws.dir).await?;
        let pending = ["b/new.txt: Add", "f.txt: Changed", "w.txt: Delete"];
        assert_eq!(ws.pending().await?, pending);
        resolve(&ws, "a.txt", KeepIncoming).await?;
        resolve(&ws, "b/c.txt", KeepIncoming).await?;
        cancel_merge(&ws.dir).await?;
        let disk = conflicting_workspace_tree().file("f.txt", "local").file("b/new.txt", "new").without("w.txt");
        assert_cancelled(&ws, disk, &pending).await
    }
}

/// Cancelled once the merge has been applied, so the clean files are on disk too.
mod after_applying {
    use super::*;

    #[tokio::test]
    async fn clean_adds_changes_and_deletes_are_undone() -> Result<(), anyhow::Error> {
        let ws = merging_clean_changes().await?;
        apply_merge(&ws.dir).await?;
        assert!(matches!(ws.active_merge().await?, Some(ActiveMerge::MergeReady { .. })));
        cancel_merge(&ws.dir).await?;
        // The deleted folder comes back with everything that was in it, and the added folders go
        assert_cancelled(&ws, workspace_tree(), &[]).await
    }

    #[tokio::test]
    async fn a_file_changed_into_a_folder_is_a_file_again() -> Result<(), anyhow::Error> {
        let incoming = base_tree().without("f.txt").file("f.txt/x.txt", "x");
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, workspace_tree(), &[]).await
    }

    #[tokio::test]
    async fn a_folder_changed_into_a_file_is_a_folder_again() -> Result<(), anyhow::Error> {
        let incoming = base_tree().without("b/d").file("b/d", "d");
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["b/d: Changed", "b/d/e.txt: Delete"]);
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, workspace_tree(), &[]).await
    }

    #[tokio::test]
    async fn resolved_conflicts_are_undone_with_the_clean_files() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        resolve(&ws, "b/c.txt", KeepWorkspace).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, conflicting_workspace_tree().file("a.txt", "incoming").file("n.txt", "n"));
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, conflicting_workspace_tree().file("a.txt", "local"), &["a.txt: Changed"]).await
    }

    #[tokio::test]
    async fn changes_made_elsewhere_since_are_kept() -> Result<(), anyhow::Error> {
        let ws = merging_clean_changes().await?;
        apply_merge(&ws.dir).await?;
        ws.write("a.txt", "local")?;
        ws.write("b/local.txt", "local")?;
        ws.rename("w.txt", "w2.txt")?;
        refresh_pending(&ws.dir).await?;
        let pending = ["a.txt: Changed", "b/local.txt: Add", "w.txt: Delete", "w2.txt: Add"];
        assert_eq!(ws.pending().await?, pending);
        cancel_merge(&ws.dir).await?;
        let disk = workspace_tree().file("a.txt", "local").file("b/local.txt", "local").without("w.txt").file("w2.txt", "w");
        assert_cancelled(&ws, disk, &pending).await
    }

    #[tokio::test]
    async fn ignored_files_in_a_deleted_folder_stay_as_it_comes_back() -> Result<(), anyhow::Error> {
        let ancestor = base_tree().file(".pvcsignore", "*.log");
        let workspace = ancestor.clone().file("w.txt", "w");
        let (ws, _) = TestWorkspace::merging(&ancestor, &workspace, &ancestor.clone().without("b")).await?;
        ws.write("b/d/debug.log", "log")?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace.clone().without("b").file("b/d/debug.log", "log"));
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, workspace.file("b/d/debug.log", "log"), &[]).await
    }

    /// What the merge added is tracked, so it goes whatever the rules say, as it would in git
    #[rstest::rstest]
    #[case::a_folder_an_ignore_rule_matches("new/build/x.o")]
    #[case::a_folder_an_ignore_rule_matches_at_the_top("build/x.o")]
    #[case::a_file_an_ignore_rule_matches("new/debug.log")]
    #[tokio::test]
    async fn added_files_an_ignore_rule_matches_go(#[case] added: &str) -> Result<(), anyhow::Error> {
        let ancestor = base_tree().file(".pvcsignore", "*.log\nbuild/\n");
        let workspace = ancestor.clone().file("w.txt", "w");
        let (ws, _) = TestWorkspace::merging(&ancestor, &workspace, &ancestor.clone().file(added, "added")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace.clone().file(added, "added"));
        cancel_merge(&ws.dir).await?;
        assert_cancelled(&ws, workspace, &[]).await
    }

    /// What isn't tracked in what the merge added stays, with the folders it's in
    #[tokio::test]
    async fn untracked_files_in_an_added_folder_an_ignore_rule_matches_stay() -> Result<(), anyhow::Error> {
        let ancestor = base_tree().file(".pvcsignore", "build/\n");
        let workspace = ancestor.clone().file("w.txt", "w");
        let (ws, _) = TestWorkspace::merging(&ancestor, &workspace, &ancestor.clone().file("new/build/x.o", "added")).await?;
        apply_merge(&ws.dir).await?;
        ws.write("new/build/other.o", "untracked")?;
        cancel_merge(&ws.dir).await?;

        assert_eq!(ws.active_merge().await?, None);
        assert_eq!(ws.disk_tree()?, workspace.file("new/build/other.o", "untracked"));
        assert!(ws.pending().await?.is_empty());
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["new/: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn ignored_files_in_an_added_folder_stay() -> Result<(), anyhow::Error> {
        let ancestor = base_tree().file(".pvcsignore", "*.log");
        let workspace = ancestor.clone().file("w.txt", "w");
        let (ws, _) = TestWorkspace::merging(&ancestor, &workspace, &ancestor.clone().file("new/sub/x.txt", "x")).await?;
        apply_merge(&ws.dir).await?;
        ws.write("new/sub/debug.log", "log")?;
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());
        cancel_merge(&ws.dir).await?;

        assert_eq!(ws.active_merge().await?, None);
        assert_eq!(ws.disk_tree()?, workspace.file("new/sub/debug.log", "log"));
        assert!(ws.pending().await?.is_empty());
        // The folders left holding only ignored files aren't ignored themselves, so they're new folders again to
        // anything that looks, as after an undo
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/sub/: Add"]);
        Ok(())
    }
}
