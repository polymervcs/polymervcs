//! `apply_merge`, which takes the clean files of a merge being resolved: it writes them to disk, adds them to the
//! merge's merged files (beside the resolved conflicts), and makes the merge ready to commit. It refuses while a
//! conflict is unresolved, or while anything is pending.
//!
//! Each merge starts from `TestWorkspace::merging`, which skips the server, with every blob already cached.

use rstest::rstest;

use common::{
    client::merge::{apply_merge, resolve_conflicts},
    db::{commit::CommitId, committedfile::CommittedFile, file::{FileEntry, FileId}, op::merge::ConflictResolution},
    testing::{TestWorkspace, Tree, rp},
    workspace::{
        activemerge::ActiveMerge,
        mergedfile::{MergedFile, MergedFileType},
        op::{pending::{refresh_pending, update_pending_file_to_be_committed}, renamefile::rename_file},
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
/// they are, and that the oracle agrees.
async fn assert_refresh_changes_nothing(ws: &mut TestWorkspace) -> Result<(), anyhow::Error> {
    let (pending, merged) = (ws.pending().await?, ws.merged().await?);
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
    assert_eq!(ws.merged().await?, merged, "refresh_pending changed the merged files");
    ws.check_disk().await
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

    /// A merge is applied only with nothing pending, as it's started, whether or not the change is where the merge
    /// writes: each of these was made while the merge was being resolved.
    #[rstest]
    #[case::an_edit_of_a_file_the_merge_changes("b/c.txt edited", &["b/c.txt: Changed"])]
    #[case::an_edit_in_a_folder_the_merge_deletes("b/d/e.txt edited", &["b/d/e.txt: Changed"])]
    #[case::an_add_where_the_merge_adds("n.txt added", &["n.txt: Add"])]
    #[case::an_edit_elsewhere("a.txt edited", &["a.txt: Changed"])]
    #[case::an_add_elsewhere("local.txt added", &["local.txt: Add"])]
    #[case::a_delete_elsewhere("w.txt deleted", &["w.txt: Delete"])]
    #[case::a_rename_of_a_file_the_merge_deletes("f.txt renamed", &["g.txt: Renamed from f.txt"])]
    #[case::a_rename_of_a_folder_the_merge_changes_in("b renamed", &["b2/: Renamed from b/"])]
    #[case::a_file_made_an_empty_folder("a.txt made a folder", &["a.txt/: Changed"])]
    #[case::a_file_made_an_empty_folder_in_a_folder_the_merge_deletes("b/d/e.txt made a folder", &["b/d/e.txt/: Changed"])]
    #[case::an_edit_not_to_be_committed("a.txt edited, not to be committed", &["a.txt: Changed (not to be committed)"])]
    #[tokio::test]
    async fn with_a_pending_change(#[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let incoming = base_tree().file("n.txt", "n").file("b/c.txt", "incoming").without("f.txt").without("b/d");
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        match change {
            "b/c.txt edited" => ws.write("b/c.txt", "local")?,
            "b/d/e.txt edited" => ws.write("b/d/e.txt", "local")?,
            "n.txt added" => ws.write("n.txt", "local")?,
            "a.txt edited" | "a.txt edited, not to be committed" => ws.write("a.txt", "local")?,
            "local.txt added" => ws.write("local.txt", "local")?,
            "w.txt deleted" => ws.remove("w.txt")?,
            "f.txt renamed" => {
                ws.rename("f.txt", "g.txt")?;
                rename_file(&ws.dir, &rp("f.txt"), rp("g.txt")).await?;
            },
            "b renamed" => {
                ws.rename("b", "b2")?;
                rename_file(&ws.dir, &rp("b"), rp("b2")).await?;
            },
            "a.txt made a folder" => {
                ws.remove("a.txt")?;
                ws.mkdir("a.txt")?;
            },
            "b/d/e.txt made a folder" => {
                ws.remove("b/d/e.txt")?;
                ws.mkdir("b/d/e.txt")?;
            },
            _ => unreachable!("{change}"),
        }
        if !change.contains("renamed") { refresh_pending(&ws.dir).await?; }
        if change.ends_with("not to be committed") { update_pending_file_to_be_committed(&ws.dir, false, rp("a.txt")).await?; }
        assert_eq!(ws.pending().await?, pending);
        assert_refused(&ws, "Cannot apply a merge while the workspace has pending changes").await
    }

    /// A folder made a file is pending once the watcher sees it, so only one it hasn't seen yet gets here. Nothing can
    /// be written under the file, and the clean delete beside it isn't made either.
    #[rstest]
    #[case::a_change_in_it(base_tree().file("b/c.txt", "incoming"))]
    #[case::an_add_in_a_folder_in_it(base_tree().file("b/new/x.txt", "x"))]
    #[tokio::test]
    async fn over_a_folder_made_a_file_without_being_recorded(#[case] incoming: Tree) -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming.without("f.txt")).await?;
        ws.remove("b")?;
        ws.write("b", "local")?;
        assert_refused(&ws, "b has been made a file, so undo that before applying the merge").await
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
        let (mut ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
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
        // Everything in a deleted folder is merged as deleted too, as when a folder is deleted by hand
        assert_ready(&ws, from, &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"]).await?;
        assert_refresh_changes_nothing(&mut ws).await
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
        let (mut ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree().file("a.txt", "same"), &base_tree().file("a.txt", "same")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("a.txt", "same"));
        assert_ready(&ws, from, &[]).await?;
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn a_file_changed_into_a_folder() -> Result<(), anyhow::Error> {
        let incoming = base_tree().without("f.txt").file("f.txt/x.txt", "x");
        let (mut ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("f.txt").file("f.txt/x.txt", "x"));
        assert_ready(&ws, from, &["f.txt/: Changed", "f.txt/x.txt: Add"]).await?;
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn a_folder_changed_into_a_file() -> Result<(), anyhow::Error> {
        let incoming = base_tree().without("b/d").file("b/d", "d");
        let (mut ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("b/d").file("b/d", "d"));
        // Unlike a deleted folder, what the folder held is merged as deleted too, as `delete_file` records it
        assert_ready(&ws, from, &["b/d: Changed", "b/d/e.txt: Delete"]).await?;
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn resolved_conflicts_stay_merged_beside_the_clean_files() -> Result<(), anyhow::Error> {
        let workspace = workspace_tree().file("a.txt", "workspace").file("f.txt", "workspace");
        let incoming = base_tree().file("a.txt", "incoming").file("f.txt", "incoming").file("n.txt", "n");
        let (mut ws, from) = TestWorkspace::merging(&base_tree(), &workspace, &incoming).await?;
        resolve_conflicts(&ws.dir, &[rp("a.txt")], ConflictResolution::KeepIncoming).await?;
        resolve_conflicts(&ws.dir, &[rp("f.txt")], ConflictResolution::KeepWorkspace).await?;
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace.file("a.txt", "incoming").file("n.txt", "n"));
        assert_ready(&ws, from, &["a.txt: Changed (KeepIncoming)", "f.txt: Changed (KeepWorkspace)", "n.txt: Add"]).await?;
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn ignored_files_in_a_deleted_folder_stay() -> Result<(), anyhow::Error> {
        let ancestor = base_tree().file(".pvcsignore", "*.log");
        let (mut ws, from) = TestWorkspace::merging(&ancestor, &ancestor.clone().file("w.txt", "w"), &ancestor.clone().without("b")).await?;
        ws.write("b/d/debug.log", "log")?;
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, ancestor.clone().file("w.txt", "w").without("b").file("b/d/debug.log", "log"));
        assert!(ws.pending().await?.is_empty());
        assert_ready(&ws, from, &["b/: Delete", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete"]).await?;
        // The folders left holding only ignored files aren't ignored themselves, so they're new folders again to
        // anything that looks, as after an undo. What they held is still merged as deleted.
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["b/: Add", "b/d/: Add"]);
        ws.check_disk().await?;
        Ok(())
    }

    /// A committed file or folder a rule added since matches, in a folder the merge deletes, is merged as deleted with
    /// it, and ignoring never applies to what's committed, so it goes too, as it would in git.
    #[rstest]
    #[case::a_folder_holding_them("b", &["b/: Delete", "b/build/: Delete", "b/build/out.o: Delete", "b/c.txt: Delete", "b/d/: Delete", "b/d/debug.log: Delete", "b/d/e.txt: Delete"])]
    #[case::an_ignored_folder("build", &["build/: Delete", "build/out.o: Delete", "build/sub/: Delete", "build/sub/x.o: Delete"])]
    #[case::an_ignored_folder_in_one("b/build", &["b/build/: Delete", "b/build/out.o: Delete"])]
    #[tokio::test]
    async fn committed_files_an_ignore_rule_matches_go_with_a_deleted_folder(#[case] deleted: &str, #[case] merged: &[&str]) -> Result<(), anyhow::Error> {
        let ancestor = base_tree()
            .file(".pvcsignore", "*.log\nbuild/\n")
            .file("b/d/debug.log", "committed")
            .file("b/build/out.o", "committed")
            .file("build/out.o", "committed")
            .file("build/sub/x.o", "committed");
        let workspace = ancestor.clone().file("w.txt", "w");
        let (mut ws, from) = TestWorkspace::merging(&ancestor, &workspace, &ancestor.clone().without(deleted)).await?;
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace.without(deleted));
        assert_ready(&ws, from, merged).await?;
        assert_refresh_changes_nothing(&mut ws).await
    }

    /// What isn't committed there is still ignored, and stays.
    #[tokio::test]
    async fn untracked_files_beside_committed_ones_an_ignore_rule_matches_stay() -> Result<(), anyhow::Error> {
        let ancestor = base_tree()
            .file(".pvcsignore", "*.log\nbuild/\n")
            .file("b/d/debug.log", "committed")
            .file("b/build/out.o", "committed");
        let workspace = ancestor.clone().file("w.txt", "w");
        let (mut ws, _) = TestWorkspace::merging(&ancestor, &workspace, &ancestor.clone().without("b")).await?;
        ws.write("b/d/other.log", "untracked")?;
        ws.write("b/build/other.o", "untracked")?;
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace.without("b").file("b/d/other.log", "untracked").file("b/build/other.o", "untracked"));
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["b/: Add", "b/d/: Add"]);
        ws.check_disk().await
    }

    #[tokio::test]
    async fn a_deleted_file_already_gone_from_disk() -> Result<(), anyhow::Error> {
        // Deleted before anything recorded it, as when the watcher hasn't caught up
        let (mut ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("f.txt").without("b")).await?;
        ws.remove("f.txt")?;
        ws.remove("b")?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("f.txt").without("b"));
        assert_ready(&ws, from, &["b/: Delete", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete"]).await?;
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn a_deleted_file_in_a_folder_made_a_file_without_being_recorded() -> Result<(), anyhow::Error> {
        // What it was in being a file, it's gone already
        let (ws, from) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("b/c.txt").without("f.txt")).await?;
        ws.remove("b")?;
        ws.write("b", "local")?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("b").file("b", "local").without("f.txt"));
        assert_ready(&ws, from, &["b/c.txt: Delete", "f.txt: Delete"]).await?;
        // Once seen, the folder made a file is pending around the merged delete, as when it's made after the merge
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["b: Changed", "b/d/: Delete", "b/d/e.txt: Delete"]);
        assert_eq!(ws.merged().await?, ["b/c.txt: Delete", "f.txt: Delete"]);
        Ok(())
    }
}
