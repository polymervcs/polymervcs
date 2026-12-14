//! `apply_merge`, which takes the clean files of a merge being resolved: it writes them to disk, adds them to the
//! merge's merged files (beside the resolved conflicts), and makes the merge ready to commit. It refuses while a
//! conflict is unresolved, or where a clean file would overwrite a pending change.
//!
//! Each merge starts from `TestWorkspace::merging`, which skips the server, with every blob already cached.

use common::{
    client::merge::{apply_merge, resolve_conflicts},
    db::{commit::CommitId, committedfile::CommittedFile, file::{FileEntry, FileId}, op::merge::ConflictResolution},
    testing::{TestWorkspace, Tree, rp},
    workspace::{
        activemerge::ActiveMerge,
        mergedfile::{MergedFile, MergedFileType},
        op::{addfile::add_file, changefile::change_file, deletefile::delete_file, pending::refresh_pending, renamefile::rename_file},
    },
};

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

async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    add_file(&ws.dir, &ws.path(path), rp(path)).await
}

async fn committed_entry(ws: &TestWorkspace, file_id: FileId) -> Result<FileEntry, anyhow::Error> {
    Ok(CommittedFile::get_by_file_id(&mut ws.repo.db.clone(), &file_id).await?.entry.0)
}

async fn apply_error(ws: &TestWorkspace) -> String {
    match apply_merge(&ws.dir).await {
        Ok(()) => panic!("The merge was applied, not refused"),
        Err(err) => err.to_string(),
    }
}

/// Checks that `refresh_pending` finds the disk as the pending changes and merged files describe it, so leaves both as
/// they are.
async fn assert_refresh_changes_nothing(ws: &TestWorkspace) -> Result<(), anyhow::Error> {
    let (pending, merged) = (ws.pending().await?, ws.merged().await?);
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
    assert_eq!(ws.merged().await?, merged, "refresh_pending changed the merged files");
    Ok(())
}

mod refused {
    use super::*;

    /// Checks `apply_merge` refuses with `message`, leaving the disk, the pending changes and the merge as they were.
    async fn assert_refused(ws: &TestWorkspace, message: &str) -> Result<(), anyhow::Error> {
        let (disk, pending, active_merge) = (ws.disk_tree()?, ws.pending().await?, ws.active_merge().await?);
        assert_eq!(apply_error(ws).await, message);
        assert_eq!(ws.disk_tree()?, disk);
        assert_eq!(ws.pending().await?, pending);
        assert_eq!(ws.active_merge().await?, active_merge);
        Ok(())
    }

    fn over_pending(path: &str) -> String {
        format!("Applying the merge would overwrite the pending changes at {path}, so undo them first")
    }

    #[tokio::test]
    async fn without_a_merge() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&base_tree()).await?;
        assert_refused(&ws, "No active merge").await
    }

    #[tokio::test]
    async fn once_it_has_been_applied() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("n.txt", "n")).await?;
        apply_merge(&ws.dir).await?;
        assert_refused(&ws, "Merge has already been applied").await
    }

    #[tokio::test]
    async fn while_a_conflict_is_unresolved() -> Result<(), anyhow::Error> {
        // A clean add beside the conflict, which isn't written either
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree().file("a.txt", "workspace"), &base_tree().file("a.txt", "incoming").file("n.txt", "n")).await?;
        assert_refused(&ws, "All conflicts must be resolved before applying a merge").await
    }

    #[tokio::test]
    async fn while_one_of_two_conflicts_is_unresolved() -> Result<(), anyhow::Error> {
        let workspace = workspace_tree().file("a.txt", "workspace").file("f.txt", "workspace");
        let incoming = base_tree().file("a.txt", "incoming").file("f.txt", "incoming");
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace, &incoming).await?;
        resolve_conflicts(&ws.dir, &[rp("a.txt")], ConflictResolution::KeepIncoming).await?;
        assert_refused(&ws, "All conflicts must be resolved before applying a merge").await
    }

    #[tokio::test]
    async fn a_changed_file_over_a_local_edit() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("b/c.txt", "incoming")).await?;
        ws.write("b/c.txt", "local")?;
        change_file(&ws.dir, &ws.path("b/c.txt")).await?;
        assert_refused(&ws, &over_pending("b/c.txt")).await
    }

    #[tokio::test]
    async fn an_added_file_over_a_local_add() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("n.txt", "incoming")).await?;
        ws.write("n.txt", "local")?;
        add(&ws, "n.txt").await?;
        assert_refused(&ws, &over_pending("n.txt")).await
    }

    #[tokio::test]
    async fn an_added_file_over_a_local_folder() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("n", "incoming")).await?;
        ws.write("n/x.txt", "local")?;
        add(&ws, "n").await?;
        assert_refused(&ws, &over_pending("n")).await
    }

    #[tokio::test]
    async fn a_deleted_file_over_a_local_edit() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("f.txt")).await?;
        ws.write("f.txt", "local")?;
        change_file(&ws.dir, &ws.path("f.txt")).await?;
        assert_refused(&ws, &over_pending("f.txt")).await
    }

    #[tokio::test]
    async fn a_deleted_folder_over_a_local_edit_in_it() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("b")).await?;
        ws.write("b/d/e.txt", "local")?;
        change_file(&ws.dir, &ws.path("b/d/e.txt")).await?;
        // The topmost of the clean deletes it's under
        assert_refused(&ws, &over_pending("b")).await
    }

    #[tokio::test]
    async fn a_deleted_folder_over_a_local_add_in_it() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("b")).await?;
        ws.write("b/d/new.txt", "local")?;
        add(&ws, "b/d/new.txt").await?;
        assert_refused(&ws, &over_pending("b")).await
    }

    #[tokio::test]
    async fn an_added_file_in_a_folder_deleted_locally() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("b/n.txt", "n")).await?;
        ws.remove("b")?;
        delete_file(&ws.dir, &ws.path("b")).await?;
        assert_refused(&ws, &over_pending("b/n.txt")).await
    }

    #[tokio::test]
    async fn a_changed_file_in_a_folder_renamed_locally() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("b/d/e.txt", "incoming")).await?;
        ws.rename("b", "b2")?;
        rename_file(&ws.dir, &rp("b"), rp("b2")).await?;
        assert_refused(&ws, &over_pending("b/d/e.txt")).await
    }

    #[tokio::test]
    async fn a_changed_file_renamed_locally() -> Result<(), anyhow::Error> {
        // Writing it at its committed path would leave two files the merge commit takes as the one committed file
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("f.txt", "incoming")).await?;
        ws.rename("f.txt", "g.txt")?;
        rename_file(&ws.dir, &rp("f.txt"), rp("g.txt")).await?;
        assert_refused(&ws, &over_pending("f.txt")).await
    }

    #[tokio::test]
    async fn a_deleted_file_renamed_locally() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("f.txt")).await?;
        ws.rename("f.txt", "g.txt")?;
        rename_file(&ws.dir, &rp("f.txt"), rp("g.txt")).await?;
        assert_refused(&ws, &over_pending("f.txt")).await
    }

    #[tokio::test]
    async fn a_deleted_folder_renamed_locally() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("b")).await?;
        ws.rename("b", "b2")?;
        rename_file(&ws.dir, &rp("b"), rp("b2")).await?;
        assert_refused(&ws, &over_pending("b")).await
    }

    #[tokio::test]
    async fn a_changed_file_over_a_local_folder_holding_an_add() -> Result<(), anyhow::Error> {
        // The folder's own change has nothing in it to lose, but the file added in it would be lost
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("f.txt", "incoming")).await?;
        ws.remove("f.txt")?;
        ws.write("f.txt/x.txt", "local")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["f.txt/: Changed", "f.txt/x.txt: Add"]);
        assert_refused(&ws, &over_pending("f.txt")).await
    }

    #[tokio::test]
    async fn a_folder_changed_into_a_file_over_a_local_add_in_it() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("b/d").file("b/d", "d")).await?;
        ws.write("b/d/new.txt", "local")?;
        add(&ws, "b/d/new.txt").await?;
        assert_refused(&ws, &over_pending("b/d")).await
    }
}

mod applied {
    use super::*;

    /// Checks the merge is ready to commit, merging `from`, with `merged` as its merged files.
    async fn assert_ready(ws: &TestWorkspace, from: CommitId, merged: &[&str]) -> Result<(), anyhow::Error> {
        let Some(ActiveMerge::MergeReady { from_commit_id, .. }) = ws.active_merge().await? else {
            panic!("The merge isn't ready: {:?}", ws.active_merge().await?);
        };
        assert_eq!(from_commit_id, from);
        assert_eq!(ws.merged().await?, merged);
        Ok(())
    }

    #[tokio::test]
    async fn clean_adds_changes_and_deletes_are_written() -> Result<(), anyhow::Error> {
        let incoming = base_tree()
            .file("n.txt", "n")
            .file("new/x.txt", "x")
            .dir("new/empty")
            .file("b/c.txt", "incoming")
            .without("f.txt")
            .without("b/d");
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;

        let expected = workspace_tree()
            .file("n.txt", "n")
            .file("new/x.txt", "x")
            .dir("new/empty")
            .file("b/c.txt", "incoming")
            .without("f.txt")
            .without("b/d");
        assert_eq!(ws.disk_tree()?, expected);
        assert!(ws.pending().await?.is_empty());
        // Only the topmost of a deleted folder is merged, as when a folder is deleted by hand
        assert_ready(&ws, from, &["b/c.txt: Changed", "b/d/: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn merged_files_name_the_workspaces_file_id_for_changes_and_deletes_and_the_incoming_one_for_adds() -> Result<(), anyhow::Error> {
        let incoming = base_tree().file("n.txt", "n").file("b/c.txt", "incoming").without("f.txt");
        let (mut ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;

        let workspace_commit = ws.working_commit().await?.unwrap();
        let workspace_ids = ws.repo.file_ids(workspace_commit).await?;
        let incoming_ids = ws.repo.file_ids(from).await?;
        let expected = [
            MergedFile {
                path: rp("b/c.txt"),
                merged_file_type: MergedFileType::Changed { changed_file_id: workspace_ids["b/c.txt"] },
                is_dir: false,
                resolution: None,
                entry: Some(committed_entry(&ws, incoming_ids["b/c.txt"]).await?),
                pre_merge: None,
            },
            MergedFile {
                path: rp("f.txt"),
                merged_file_type: MergedFileType::Delete { delete_file_id: workspace_ids["f.txt"] },
                is_dir: false,
                resolution: None,
                entry: None,
                pre_merge: None,
            },
            MergedFile {
                path: rp("n.txt"),
                merged_file_type: MergedFileType::Add { added_file_id: incoming_ids["n.txt"] },
                is_dir: false,
                resolution: None,
                entry: Some(committed_entry(&ws, incoming_ids["n.txt"]).await?),
                pre_merge: None,
            },
        ];
        let active_merge = ws.active_merge().await?.unwrap();
        let mut merged_files = active_merge.merged_files().to_vec();
        merged_files.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(merged_files, expected);
        Ok(())
    }

    #[tokio::test]
    async fn with_nothing_clean_the_merge_is_ready_with_nothing_merged() -> Result<(), anyhow::Error> {
        // Both sides made the same change, and the workspace one more
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree().file("a.txt", "same"), &base_tree().file("a.txt", "same")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "same"));
        assert_ready(&ws, from, &[]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn a_file_changed_into_a_folder() -> Result<(), anyhow::Error> {
        let incoming = base_tree().without("f.txt").file("f.txt/x.txt", "x");
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("f.txt").file("f.txt/x.txt", "x"));
        assert_ready(&ws, from, &["f.txt/: Changed", "f.txt/x.txt: Add"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn a_folder_changed_into_a_file() -> Result<(), anyhow::Error> {
        let incoming = base_tree().without("b/d").file("b/d", "d");
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("b/d").file("b/d", "d"));
        // Unlike a deleted folder, what the folder held is merged as deleted too, as `delete_file` records it
        assert_ready(&ws, from, &["b/d: Changed", "b/d/e.txt: Delete"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn resolved_conflicts_stay_merged_beside_the_clean_files() -> Result<(), anyhow::Error> {
        let workspace = workspace_tree().file("a.txt", "workspace").file("f.txt", "workspace");
        let incoming = base_tree().file("a.txt", "incoming").file("f.txt", "incoming").file("n.txt", "n");
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace, &incoming).await?;
        resolve_conflicts(&ws.dir, &[rp("a.txt")], ConflictResolution::KeepIncoming).await?;
        resolve_conflicts(&ws.dir, &[rp("f.txt")], ConflictResolution::KeepWorkspace).await?;
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace.file("a.txt", "incoming").file("n.txt", "n"));
        assert_ready(&ws, from, &["a.txt: Changed (KeepIncoming)", "f.txt: Changed (KeepWorkspace)", "n.txt: Add"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn pending_changes_elsewhere_are_kept() -> Result<(), anyhow::Error> {
        let incoming = base_tree().file("n.txt", "n").file("b/c.txt", "incoming").without("b/d");
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        ws.write("a.txt", "local")?;
        ws.write("b/local.txt", "local")?;
        ws.rename("w.txt", "w2.txt")?;
        ws.remove("f.txt")?;
        refresh_pending(&ws.dir).await?;
        let pending = ws.pending().await?;
        assert_eq!(pending, ["a.txt: Changed", "b/local.txt: Add", "f.txt: Delete", "w.txt: Delete", "w2.txt: Add"]);
        apply_merge(&ws.dir).await?;

        let expected = workspace_tree()
            .file("a.txt", "local")
            .file("b/local.txt", "local")
            .without("w.txt")
            .file("w2.txt", "w")
            .without("f.txt")
            .file("n.txt", "n")
            .file("b/c.txt", "incoming")
            .without("b/d");
        assert_eq!(ws.disk_tree()?, expected);
        assert_eq!(ws.pending().await?, pending);
        assert_ready(&ws, from, &["b/c.txt: Changed", "b/d/: Delete", "n.txt: Add"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn ignored_files_in_a_deleted_folder_stay() -> Result<(), anyhow::Error> {
        let ancestor = base_tree().file(".pvcsignore", "*.log");
        let (ws, from) = TestWorkspace::merging(&ancestor, &ancestor.clone().file("w.txt", "w"), &ancestor.clone().without("b")).await?;
        ws.write("b/d/debug.log", "log")?;
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, ancestor.clone().file("w.txt", "w").without("b").file("b/d/debug.log", "log"));
        assert!(ws.pending().await?.is_empty());
        assert_ready(&ws, from, &["b/: Delete"]).await?;
        // The folders left holding only ignored files aren't ignored themselves, so they're new folders again to
        // anything that looks, as after an undo
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["b/: Add", "b/d/: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_file_already_gone_from_disk() -> Result<(), anyhow::Error> {
        // Deleted before anything recorded it, as when the watcher hasn't caught up
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("f.txt").without("b")).await?;
        ws.remove("f.txt")?;
        ws.remove("b")?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("f.txt").without("b"));
        assert_ready(&ws, from, &["b/: Delete", "f.txt: Delete"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn a_folder_changed_locally_takes_an_incoming_folder_in_its_place() -> Result<(), anyhow::Error> {
        // Both sides made the file a folder, holding different files; the folder's own pending change is replaced by
        // the merged one, and the file added in it stays pending
        let incoming = base_tree().without("f.txt").file("f.txt/x.txt", "x");
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        ws.remove("f.txt")?;
        ws.write("f.txt/y.txt", "local")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["f.txt/: Changed", "f.txt/y.txt: Add"]);
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().without("f.txt").file("f.txt/x.txt", "x").file("f.txt/y.txt", "local"));
        assert_eq!(ws.pending().await?, ["f.txt/y.txt: Add"]);
        assert_ready(&ws, from, &["f.txt/: Changed", "f.txt/x.txt: Add"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }

    #[tokio::test]
    async fn a_folder_changed_locally_and_left_empty_is_replaced_by_an_incoming_file() -> Result<(), anyhow::Error> {
        // The folder's own change has nothing in it to lose
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file("f.txt", "incoming")).await?;
        ws.remove("f.txt")?;
        ws.mkdir("f.txt")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["f.txt/: Changed"]);
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().file("f.txt", "incoming"));
        assert!(ws.pending().await?.is_empty());
        assert_ready(&ws, from, &["f.txt: Changed"]).await?;
        assert_refresh_changes_nothing(&ws).await
    }
}
