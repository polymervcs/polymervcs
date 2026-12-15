//! `resolve_conflicts`, which settles each conflict of a merge being resolved by keeping one side: it writes that side
//! to disk and adds it to the merge's merged files, keeping a local change to the file (in the merged file's
//! `pre_merge`) in place of its pending change. And `unresolve_conflict`, which takes a resolution back, putting back
//! the local change or the workspace's committed file.
//!
//! Each merge starts from `TestWorkspace::merging`, which skips the server, with every blob already cached.

use common::{
    client::merge::{apply_merge, resolve_conflicts, unresolve_conflict},
    db::{committedfile::CommittedFile, file::{FileEntry, FileId}, op::merge::ConflictResolution},
    testing::{TestWorkspace, Tree, rp},
    workspace::{
        activemerge::ActiveMerge,
        manytomany::pendingfile::PendingFileType,
        mergedfile::{MergedFile, MergedFileType},
        op::{
            changefile::change_file,
            deletefile::delete_file,
            pending::{refresh_pending, update_pending_file_to_be_committed},
            renamefile::rename_file,
        },
    },
};

use ConflictResolution::{KeepIncoming, KeepWorkspace, Merged};

/// Files and folders at three depths.
fn base_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .file("f.txt", "f")
}

/// The workspace's commit: both `a.txt` and `b/c.txt` changed, and a file only it added.
fn workspace_tree() -> Tree {
    base_tree().file("a.txt", "workspace").file("b/c.txt", "workspace").file("w.txt", "w")
}

/// The incoming commit: `a.txt` and `b/c.txt` changed differently, so both conflict, and a clean add.
fn incoming_tree() -> Tree {
    base_tree().file("a.txt", "incoming").file("b/c.txt", "incoming").file("n.txt", "n")
}

/// A workspace merging the incoming tree, with conflicts at `a.txt` and `b/c.txt` and nothing resolved.
async fn conflicting() -> Result<TestWorkspace, anyhow::Error> {
    let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming_tree()).await?;
    assert_eq!(resolutions(&ws).await?, ["a.txt: unresolved", "b/c.txt: unresolved"]);
    Ok(ws)
}

async fn resolve(ws: &TestWorkspace, path: &str, resolution: ConflictResolution) -> Result<(), anyhow::Error> {
    resolve_conflicts(&ws.dir, &[rp(path)], resolution).await
}

async fn resolve_error(ws: &TestWorkspace, paths: &[&str], resolution: ConflictResolution) -> String {
    let paths = paths.iter().map(|path| rp(path)).collect::<Vec<_>>();
    match resolve_conflicts(&ws.dir, &paths, resolution).await {
        Ok(()) => panic!("{paths:?} were resolved, not refused"),
        Err(err) => err.to_string(),
    }
}

async fn unresolve_error(ws: &TestWorkspace, path: &str) -> String {
    match unresolve_conflict(&ws.dir, &rp(path)).await {
        Ok(()) => panic!("{path} was unresolved, not refused"),
        Err(err) => err.to_string(),
    }
}

/// The merge's conflicts, sorted by path, each as its path and its resolution (`unresolved` for none).
async fn resolutions(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    let Some(ActiveMerge::ResolvingMerge { conflicts, .. }) = ws.active_merge().await? else {
        panic!("The merge isn't being resolved: {:?}", ws.active_merge().await?);
    };
    let mut lines = conflicts.iter()
        .map(|conflict| match conflict.resolution {
            Some(resolution) => format!("{}: {resolution:?}", conflict.path),
            None => format!("{}: unresolved", conflict.path),
        })
        .collect::<Vec<_>>();
    lines.sort();
    Ok(lines)
}

/// The merged file at `path`.
async fn merged_file(ws: &TestWorkspace, path: &str) -> Result<MergedFile, anyhow::Error> {
    let active_merge = ws.active_merge().await?.expect("No merge");
    Ok(active_merge.merged_files().iter().find(|merged_file| merged_file.path == rp(path)).cloned().expect("Not merged"))
}

/// The `FileId` the workspace's commit has at `path`.
async fn workspace_file_id(ws: &mut TestWorkspace, path: &str) -> Result<FileId, anyhow::Error> {
    let commit = ws.working_commit().await?.expect("No commit");
    Ok(ws.repo.file_ids(commit).await?[path])
}

/// The entry the incoming commit has at `path`.
async fn incoming_entry(ws: &mut TestWorkspace, path: &str) -> Result<FileEntry, anyhow::Error> {
    let from = *ws.active_merge().await?.expect("No merge").from_commit_id();
    let file_id = ws.repo.file_ids(from).await?[path];
    committed_entry(ws, file_id).await
}

async fn committed_entry(ws: &TestWorkspace, file_id: FileId) -> Result<FileEntry, anyhow::Error> {
    Ok(CommittedFile::get_by_file_id(&mut ws.repo.db.clone(), &file_id).await?.entry.0)
}

/// Checks that `refresh_pending` finds the disk as the pending changes and merged files describe it, so leaves both as
/// they are, and that the oracle agrees.
async fn assert_refresh_changes_nothing(ws: &mut TestWorkspace) -> Result<(), anyhow::Error> {
    let (pending, merged) = (ws.pending().await?, ws.merged().await?);
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
    assert_eq!(ws.merged().await?, merged, "refresh_pending changed the merged files");
    ws.check_disk().await
}

/// Checks that an operation was refused, leaving the disk, the pending changes and the merge as they were before it.
struct Unchanged {
    disk: Tree,
    pending: Vec<String>,
    active_merge: Option<ActiveMerge>,
}

impl Unchanged {
    async fn before(ws: &TestWorkspace) -> Result<Self, anyhow::Error> {
        Ok(Self { disk: ws.disk_tree()?, pending: ws.pending().await?, active_merge: ws.active_merge().await? })
    }

    async fn check(self, ws: &TestWorkspace) -> Result<(), anyhow::Error> {
        assert_eq!(ws.disk_tree()?, self.disk);
        assert_eq!(ws.pending().await?, self.pending);
        assert_eq!(ws.active_merge().await?, self.active_merge);
        Ok(())
    }
}

mod resolved {
    use super::*;

    #[tokio::test]
    async fn keep_incoming_writes_the_incoming_file() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;

        // Only the one conflict: the clean add isn't written until the merge is applied
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(resolutions(&ws).await?, ["a.txt: KeepIncoming", "b/c.txt: unresolved"]);
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepIncoming)"]);
        let expected = MergedFile {
            path: rp("a.txt"),
            merged_file_type: MergedFileType::Changed { changed_file_id: workspace_file_id(&mut ws, "a.txt").await? },
            is_dir: false,
            resolution: Some(KeepIncoming),
            entry: Some(incoming_entry(&mut ws, "a.txt").await?),
            pre_merge: None,
        };
        assert_eq!(merged_file(&ws, "a.txt").await?, expected);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_workspace_keeps_the_workspaces_file() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree());
        assert!(ws.pending().await?.is_empty());
        assert_eq!(resolutions(&ws).await?, ["a.txt: KeepWorkspace", "b/c.txt: unresolved"]);
        // The merge commit takes it even though it's the workspace's version
        let workspace_file_id = workspace_file_id(&mut ws, "a.txt").await?;
        let expected = MergedFile {
            path: rp("a.txt"),
            merged_file_type: MergedFileType::Changed { changed_file_id: workspace_file_id },
            is_dir: false,
            resolution: Some(KeepWorkspace),
            entry: Some(committed_entry(&ws, workspace_file_id).await?),
            pre_merge: None,
        };
        assert_eq!(merged_file(&ws, "a.txt").await?, expected);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_workspace_rewrites_the_workspaces_file_where_it_was_removed_without_being_recorded() -> Result<(), anyhow::Error> {
        // With nothing pending there, the workspace's version is its commit's
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree());
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepWorkspace)"]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn several_at_once() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve_conflicts(&ws.dir, &[rp("a.txt"), rp("b/c.txt")], KeepIncoming).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming").file("b/c.txt", "incoming"));
        assert_eq!(resolutions(&ws).await?, ["a.txt: KeepIncoming", "b/c.txt: KeepIncoming"]);
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepIncoming)", "b/c.txt: Changed (KeepIncoming)"]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn each_side_for_a_different_conflict() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        resolve(&ws, "b/c.txt", KeepIncoming).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("b/c.txt", "incoming"));
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepWorkspace)", "b/c.txt: Changed (KeepIncoming)"]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn a_file_both_sides_added() -> Result<(), anyhow::Error> {
        // The workspace's commit has it, so the merge commit changes the workspace's file
        let (mut ws, _) = TestWorkspace::merging(&base_tree(), &base_tree().file("n.txt", "workspace"), &base_tree().file("n.txt", "incoming")).await?;
        assert_eq!(resolutions(&ws).await?, ["n.txt: unresolved"]);
        resolve(&ws, "n.txt", KeepIncoming).await?;
        assert_eq!(ws.disk_tree()?, base_tree().file("n.txt", "incoming"));
        let merged = merged_file(&ws, "n.txt").await?;
        assert_eq!(merged.merged_file_type, MergedFileType::Changed { changed_file_id: workspace_file_id(&mut ws, "n.txt").await? });
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn and_the_merge_is_applied_with_them() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        resolve(&ws, "b/c.txt", KeepWorkspace).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming").file("n.txt", "n"));
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepIncoming)", "b/c.txt: Changed (KeepWorkspace)", "n.txt: Add"]);
        assert_refresh_changes_nothing(&mut ws).await
    }
}

/// A local change to the conflicted file is kept in the merged file's `pre_merge`, in place of its pending change.
mod over_a_local_change {
    use super::*;

    #[tokio::test]
    async fn keep_incoming_replaces_a_local_edit() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
        resolve(&ws, "a.txt", KeepIncoming).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepIncoming)"]);
        let workspace_file_id = workspace_file_id(&mut ws, "a.txt").await?;
        let merged = merged_file(&ws, "a.txt").await?;
        assert_eq!(merged.entry, Some(incoming_entry(&mut ws, "a.txt").await?));
        let pre_merge = merged.pre_merge.expect("The local edit wasn't kept");
        assert_eq!(pre_merge.pending_file_type, PendingFileType::Changed { changed_file_id: workspace_file_id });
        assert!(!pre_merge.is_dir);
        assert!(pre_merge.to_be_committed);
        // The local edit, which is neither side's file
        let Some(local_entry @ FileEntry::File(_)) = pre_merge.entry else { panic!("The local edit's entry wasn't kept") };
        assert_ne!(local_entry, committed_entry(&ws, workspace_file_id).await?);
        assert_ne!(Some(local_entry), merged.entry);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_workspace_keeps_a_local_edit() -> Result<(), anyhow::Error> {
        // The local edit is a workspace change too, so it stays on disk and the merge commit takes it
        let mut ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "local"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepWorkspace)"]);
        let merged = merged_file(&ws, "a.txt").await?;
        let pre_merge = merged.pre_merge.expect("The local edit wasn't kept");
        assert_eq!(merged.entry, pre_merge.entry);
        assert!(merged.entry.is_some());
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_workspace_keeps_a_local_delete() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        delete_file(&ws.dir, &ws.path("a.txt")).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Delete"]);
        resolve(&ws, "a.txt", KeepWorkspace).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().without("a.txt"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.merged().await?, ["a.txt: Delete (KeepWorkspace)"]);
        let workspace_file_id = workspace_file_id(&mut ws, "a.txt").await?;
        let merged = merged_file(&ws, "a.txt").await?;
        assert_eq!(merged.merged_file_type, MergedFileType::Delete { delete_file_id: workspace_file_id });
        assert_eq!(merged.entry, None);
        let pre_merge = merged.pre_merge.expect("The local delete wasn't kept");
        assert_eq!(pre_merge.pending_file_type, PendingFileType::Delete { delete_file_id: workspace_file_id });
        assert_eq!(pre_merge.entry, None);
        assert_refresh_changes_nothing(&mut ws).await?;

        // And the merge commit takes the delete
        resolve(&ws, "b/c.txt", KeepIncoming).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("a.txt").file("b/c.txt", "incoming").file("n.txt", "n"));
        assert_eq!(ws.merged().await?, ["a.txt: Delete (KeepWorkspace)", "b/c.txt: Changed (KeepIncoming)", "n.txt: Add"]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_incoming_brings_back_a_file_deleted_locally() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        delete_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepIncoming)"]);
        let pre_merge = merged_file(&ws, "a.txt").await?.pre_merge.expect("The local delete wasn't kept");
        assert!(matches!(pre_merge.pending_file_type, PendingFileType::Delete { .. }));
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn a_local_edit_not_to_be_committed_is_kept_as_such() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        update_pending_file_to_be_committed(&ws.dir, false, rp("a.txt")).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Changed (not to be committed)"]);
        resolve(&ws, "a.txt", KeepIncoming).await?;
        assert!(!merged_file(&ws, "a.txt").await?.pre_merge.expect("The local edit wasn't kept").to_be_committed);
        Ok(())
    }

    #[tokio::test]
    async fn keep_incoming_replaces_an_empty_folder_made_locally() -> Result<(), anyhow::Error> {
        // The folder's own change has nothing in it to lose
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        ws.mkdir("a.txt")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["a.txt/: Changed"]);
        resolve(&ws, "a.txt", KeepIncoming).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepIncoming)"]);
        let workspace_file_id = workspace_file_id(&mut ws, "a.txt").await?;
        let pre_merge = merged_file(&ws, "a.txt").await?.pre_merge.expect("The local folder wasn't kept");
        assert_eq!(pre_merge.pending_file_type, PendingFileType::Changed { changed_file_id: workspace_file_id });
        assert!(pre_merge.is_dir);
        assert_eq!(pre_merge.entry, Some(FileEntry::Directory));
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_workspace_keeps_an_empty_folder_made_locally() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        ws.mkdir("a.txt")?;
        refresh_pending(&ws.dir).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().without("a.txt").dir("a.txt"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.merged().await?, ["a.txt/: Changed (KeepWorkspace)"]);
        let merged = merged_file(&ws, "a.txt").await?;
        assert_eq!(merged.entry, Some(FileEntry::Directory));
        assert!(merged.pre_merge.expect("The local folder wasn't kept").is_dir);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn pending_changes_elsewhere_are_kept() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.write("b/c.txt", "local")?;
        ws.write("f.txt", "local")?;
        ws.write("b/new.txt", "new")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["b/c.txt: Changed", "b/new.txt: Add", "f.txt: Changed"]);
        resolve(&ws, "a.txt", KeepIncoming).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming").file("b/c.txt", "local").file("f.txt", "local").file("b/new.txt", "new"));
        assert_eq!(ws.pending().await?, ["b/c.txt: Changed", "b/new.txt: Add", "f.txt: Changed"]);
        assert_refresh_changes_nothing(&mut ws).await
    }
}

mod resolve_refused {
    use super::*;

    #[tokio::test]
    async fn without_a_merge() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&base_tree()).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, &["a.txt"], KeepIncoming).await, "No active merge");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn once_the_merge_has_been_applied() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve_conflicts(&ws.dir, &[rp("a.txt"), rp("b/c.txt")], KeepWorkspace).await?;
        apply_merge(&ws.dir).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, &["a.txt"], KeepIncoming).await, "Merge has already been applied");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn for_a_path_with_no_conflict() -> Result<(), anyhow::Error> {
        // A clean file, a file neither side changed, and one that isn't there
        let ws = conflicting().await?;
        let unchanged = Unchanged::before(&ws).await?;
        for path in ["n.txt", "f.txt", "nope.txt", "b"] {
            assert_eq!(resolve_error(&ws, &[path], KeepIncoming).await, format!("No conflict found for {path}"));
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn when_already_resolved() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        let unchanged = Unchanged::before(&ws).await?;
        for resolution in [KeepIncoming, KeepWorkspace] {
            assert_eq!(resolve_error(&ws, &["a.txt"], resolution).await, "a.txt has already been resolved, so undo its resolution first");
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn as_merged_without_a_merge_tools_result() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, &["a.txt"], Merged).await, "Only a merge tool's result can resolve a.txt as merged");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn in_a_folder_deleted_locally() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.remove("b")?;
        delete_file(&ws.dir, &ws.path("b")).await?;
        let unchanged = Unchanged::before(&ws).await?;
        for resolution in [KeepIncoming, KeepWorkspace] {
            assert_eq!(resolve_error(&ws, &["b/c.txt"], resolution).await, "b has been deleted or renamed, so undo that before resolving b/c.txt");
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn in_a_folder_renamed_locally() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        ws.rename("b", "b2")?;
        rename_file(&ws.dir, &rp("b"), rp("b2")).await?;
        let unchanged = Unchanged::before(&ws).await?;
        for resolution in [KeepIncoming, KeepWorkspace] {
            assert_eq!(resolve_error(&ws, &["b/c.txt"], resolution).await, "b has been deleted or renamed, so undo that before resolving b/c.txt");
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn when_renamed_locally() -> Result<(), anyhow::Error> {
        // Writing either side at its committed path would leave the merge and the rename both naming the workspace's
        // committed file, which the merge commit would take as two changes to it
        let ws = conflicting().await?;
        ws.rename("a.txt", "z.txt")?;
        rename_file(&ws.dir, &rp("a.txt"), rp("z.txt")).await?;
        assert_eq!(ws.pending().await?, ["z.txt: Renamed from a.txt"]);
        let unchanged = Unchanged::before(&ws).await?;
        for resolution in [KeepIncoming, KeepWorkspace] {
            assert_eq!(resolve_error(&ws, &["a.txt"], resolution).await, "a.txt has been renamed, so undo that before resolving it");
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn over_a_folder_made_locally_holding_an_add() -> Result<(), anyhow::Error> {
        // Writing a file would delete the folder and the file added in it, and keeping the folder would keep only the
        // folder's own change with the resolution, so it couldn't be taken back with what was added in it
        let ws = conflicting().await?;
        ws.remove("a.txt")?;
        ws.write("a.txt/x.txt", "local")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["a.txt/: Changed", "a.txt/x.txt: Add"]);
        let unchanged = Unchanged::before(&ws).await?;
        for resolution in [KeepIncoming, KeepWorkspace] {
            assert_eq!(resolve_error(&ws, &["a.txt"], resolution).await, "a.txt has pending changes in it, so undo them before resolving it");
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn in_a_folder_made_a_file_locally() -> Result<(), anyhow::Error> {
        // Neither side can be written under the file, and keeping the local delete would merge a delete of the
        // workspace's file alone, under a file the merge doesn't know about
        let ws = conflicting().await?;
        ws.remove("b")?;
        ws.write("b", "local")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["b: Changed", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete"]);
        let unchanged = Unchanged::before(&ws).await?;
        for resolution in [KeepIncoming, KeepWorkspace] {
            assert_eq!(resolve_error(&ws, &["b/c.txt"], resolution).await, "b has been made a file, so undo that before resolving b/c.txt");
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn in_a_folder_made_a_file_without_being_recorded() -> Result<(), anyhow::Error> {
        // As the watcher hasn't caught up, so nothing is pending
        let ws = conflicting().await?;
        ws.remove("b")?;
        ws.write("b", "local")?;
        let unchanged = Unchanged::before(&ws).await?;
        for resolution in [KeepIncoming, KeepWorkspace] {
            assert_eq!(resolve_error(&ws, &["b/c.txt"], resolution).await, "b has been made a file, so undo that before resolving b/c.txt");
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn paths_are_resolved_in_turn_so_those_before_a_refused_one_stay_resolved() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        assert_eq!(resolve_error(&ws, &["a.txt", "nope.txt", "b/c.txt"], KeepIncoming).await, "No conflict found for nope.txt");
        assert_eq!(resolutions(&ws).await?, ["a.txt: KeepIncoming", "b/c.txt: unresolved"]);
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "incoming"));
        Ok(())
    }
}

mod unresolved {
    use super::*;

    /// Checks the merge is back where `conflicting` left it, with `pending` and `disk` as they were before resolving.
    async fn assert_unresolved(ws: &mut TestWorkspace, disk: Tree, pending: &[&str]) -> Result<(), anyhow::Error> {
        assert_eq!(ws.disk_tree()?, disk);
        assert_eq!(ws.pending().await?, pending);
        assert_eq!(resolutions(ws).await?, ["a.txt: unresolved", "b/c.txt: unresolved"]);
        assert!(ws.merged().await?.is_empty());
        assert_refresh_changes_nothing(ws).await
    }

    #[tokio::test]
    async fn keep_incoming_puts_back_the_workspaces_file() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree(), &[]).await
    }

    #[tokio::test]
    async fn keep_workspace_leaves_the_workspaces_file() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree(), &[]).await
    }

    #[tokio::test]
    async fn puts_back_a_local_edit_replaced_by_the_incoming_file() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree().file("a.txt", "local"), &["a.txt: Changed"]).await
    }

    #[tokio::test]
    async fn puts_back_a_kept_local_edit_as_pending() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree().file("a.txt", "local"), &["a.txt: Changed"]).await
    }

    #[tokio::test]
    async fn puts_back_a_kept_local_delete_as_pending() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        delete_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree().without("a.txt"), &["a.txt: Delete"]).await
    }

    #[tokio::test]
    async fn deletes_the_incoming_file_written_over_a_local_delete() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        delete_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree().without("a.txt"), &["a.txt: Delete"]).await
    }

    #[tokio::test]
    async fn keeps_a_local_edit_not_to_be_committed_as_such() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        update_pending_file_to_be_committed(&ws.dir, false, rp("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree().file("a.txt", "local"), &["a.txt: Changed (not to be committed)"]).await
    }

    #[tokio::test]
    async fn puts_back_an_empty_folder_made_locally() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        ws.mkdir("a.txt")?;
        refresh_pending(&ws.dir).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree().without("a.txt").dir("a.txt"), &["a.txt/: Changed"]).await
    }

    #[tokio::test]
    async fn puts_back_a_kept_empty_folder_made_locally_as_pending() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.remove("a.txt")?;
        ws.mkdir("a.txt")?;
        refresh_pending(&ws.dir).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_unresolved(&mut ws, workspace_tree().without("a.txt").dir("a.txt"), &["a.txt/: Changed"]).await
    }

    #[tokio::test]
    async fn leaves_the_other_resolutions() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        resolve(&ws, "b/c.txt", KeepIncoming).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("b/c.txt", "incoming"));
        assert_eq!(resolutions(&ws).await?, ["a.txt: unresolved", "b/c.txt: KeepIncoming"]);
        assert_eq!(ws.merged().await?, ["b/c.txt: Changed (KeepIncoming)"]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn and_resolved_again_the_other_way() -> Result<(), anyhow::Error> {
        let mut ws = conflicting().await?;
        ws.write("a.txt", "local")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        unresolve_conflict(&ws.dir, &rp("a.txt")).await?;
        resolve(&ws, "a.txt", KeepWorkspace).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "local"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.merged().await?, ["a.txt: Changed (KeepWorkspace)"]);
        assert_refresh_changes_nothing(&mut ws).await
    }
}

mod unresolve_refused {
    use super::*;

    #[tokio::test]
    async fn without_a_merge() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&base_tree()).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(unresolve_error(&ws, "a.txt").await, "No active merge");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn once_the_merge_has_been_applied() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve_conflicts(&ws.dir, &[rp("a.txt"), rp("b/c.txt")], KeepIncoming).await?;
        apply_merge(&ws.dir).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(unresolve_error(&ws, "a.txt").await, "Merge has already been applied, so it can only be cancelled as a whole");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn for_a_conflict_not_resolved() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(unresolve_error(&ws, "b/c.txt").await, "No resolved conflict found for b/c.txt");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn for_a_path_with_no_conflict() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(unresolve_error(&ws, "n.txt").await, "No resolved conflict found for n.txt");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn when_the_file_has_changed_since() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        ws.write("a.txt", "edited after")?;
        change_file(&ws.dir, &ws.path("a.txt")).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(unresolve_error(&ws, "a.txt").await, "a.txt has been changed since the merge, so undo that first");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn when_the_file_has_been_deleted_since() -> Result<(), anyhow::Error> {
        let ws = conflicting().await?;
        resolve(&ws, "a.txt", KeepIncoming).await?;
        ws.remove("a.txt")?;
        delete_file(&ws.dir, &ws.path("a.txt")).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Delete"]);
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(unresolve_error(&ws, "a.txt").await, "a.txt has been changed since the merge, so undo that first");
        unchanged.check(&ws).await
    }
}
