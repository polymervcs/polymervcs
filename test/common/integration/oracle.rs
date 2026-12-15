//! `TestWorkspace::disk_mismatches`, the check that the pending changes, on top of the working commit, describe what's
//! on disk. Random sequences of edits rely on it to say whether the operations kept the pending changes right, so it's
//! checked both ways here: every state the operations reach from ordinary edits passes, and every way of getting the
//! rows wrong, written by hand, is reported.

use std::collections::BTreeMap;

use common::{
    client::merge::{apply_merge, resolve_conflicts},
    db::{file::FileId, op::merge::ConflictResolution},
    open_workspace_db,
    testing::{TestWorkspace, Tree, rp},
    workspace::{
        activemerge::ActiveMerge,
        manytomany::pendingfile::{PendingFile, PendingFileType},
        mergedfile::MergedFile,
        op::{
            addfile::add_file,
            changefile::change_file,
            deletefile::delete_file,
            pending::refresh_pending,
            renamefile::rename_file,
            undo::undo,
        },
        workspace::{Workspace, WorkspaceId},
    },
};
use rstest::rstest;

const FILE: bool = false;
const DIR: bool = true;

fn tree() -> Tree {
    Tree::new()
        .file(".pvcsignore", "*.log\nbuild/\n")
        .file("a/b.txt", "b")
        .file("a/c.txt", "c")
        .file("build/keep.txt", "keep")
        .file("d/e/f.txt", "f")
        .file("g.txt", "g")
        .file("tracked.log", "t")
        .dir("empty")
}

async fn clean() -> Result<TestWorkspace, anyhow::Error> {
    TestWorkspace::with_tree(&tree()).await
}

/// The `FileId` of each committed path.
async fn file_ids(ws: &mut TestWorkspace) -> Result<BTreeMap<String, FileId>, anyhow::Error> {
    let commit_id = ws.working_commit().await?.expect("a working commit");
    ws.repo.file_ids(commit_id).await
}

/// Writes a pending row as it's given, whatever the disk holds.
async fn row(ws: &TestWorkspace, path: &str, pending_file_type: PendingFileType, is_dir: bool) -> Result<(), anyhow::Error> {
    toasty::create!(PendingFile {
        path: rp(path),
        pending_file_type,
        is_dir,
        to_be_committed: true,
        workspace_id: WorkspaceId::default(),
    }).exec(&mut open_workspace_db(&ws.dir).await?).await?;
    Ok(())
}

async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    add_file(&ws.dir, &ws.path(path), rp(path)).await
}

/// Renames on disk, then tells `rename_file`, as the watcher does on Windows.
async fn renamed(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &rp(from), rp(to)).await
}

/// Deletes on disk, then tells `delete_file`.
async fn removed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    ws.remove(path)?;
    delete_file(&ws.dir, &ws.path(path)).await
}

/// Writes a file, then tells `change_file`.
async fn changed(ws: &TestWorkspace, path: &str, contents: &str) -> Result<(), anyhow::Error> {
    ws.write(path, contents)?;
    change_file(&ws.dir, &ws.path(path)).await
}

#[tokio::test]
async fn a_clean_workspace_matches() -> Result<(), anyhow::Error> {
    let mut ws = clean().await?;
    assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
    ws.check_disk().await?;
    Ok(())
}

#[tokio::test]
async fn a_workspace_with_no_commits_holds_only_what_s_added() -> Result<(), anyhow::Error> {
    let mut ws = TestWorkspace::new().await?;
    assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());

    ws.write("a/x.txt", "x")?;
    assert_eq!(ws.disk_mismatches().await?, ["a/x.txt: on disk, not committed or pending", "a: on disk, not committed or pending"]);
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
    Ok(())
}

#[tokio::test]
async fn check_disk_lists_the_mismatches_and_what_s_pending() -> Result<(), anyhow::Error> {
    let mut ws = clean().await?;
    ws.write("a/b.txt", "changed")?;
    ws.write("h.txt", "h")?;
    add(&ws, "h.txt").await?;
    ws.remove("h.txt")?;

    let err = ws.check_disk().await.expect_err("the disk doesn't match");
    assert_eq!(err.to_string(), [
        "The pending changes don't describe what's on disk:",
        r#"a/b.txt: File("b") expected, File("changed") on disk"#,
        "h.txt: a file expected, not on disk",
        "pending:",
        "h.txt: Add",
    ].join("\n"));
    Ok(())
}

/// A merge's merged files are folded into the pending rows, as a commit takes them.
mod a_merge {
    use super::*;

    /// The incoming commit adds a file and a folder with a file in it, changes a file, and deletes a file and a folder.
    async fn applied() -> Result<TestWorkspace, anyhow::Error> {
        let incoming = tree().file("n.txt", "n").file("new/x.txt", "x").file("a/b.txt", "incoming").without("g.txt").without("d");
        let (ws, _) = TestWorkspace::merging(&tree(), &tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;
        Ok(ws)
    }

    /// The merged files, as the merge is ready to commit with them.
    async fn set_merged(ws: &TestWorkspace, merged_files: Vec<MergedFile>) -> Result<(), anyhow::Error> {
        let Some(ActiveMerge::MergeReady { from_commit_id, .. }) = ws.active_merge().await? else { panic!("The merge isn't ready") };
        Workspace::update_by_workspace_id(WorkspaceId::default())
            .active_merge(toasty::Json(Some(ActiveMerge::MergeReady { from_commit_id, merged_files: toasty::Json(merged_files) })))
            .exec(&mut open_workspace_db(&ws.dir).await?).await?;
        Ok(())
    }

    #[tokio::test]
    async fn as_applied_matches() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
        Ok(())
    }

    #[tokio::test]
    async fn being_resolved_matches() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&tree(), &tree().file("g.txt", "workspace"), &tree().file("g.txt", "incoming").file("n.txt", "n")).await?;
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
        resolve_conflicts(&ws.dir, &[rp("g.txt")], ConflictResolution::KeepIncoming).await?;
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
        Ok(())
    }

    /// What the merge wrote and deleted is checked as pending rows would be, unless something pending replaces it.
    #[tokio::test]
    async fn what_it_wrote_and_deleted_is_checked() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("n.txt")?;
        ws.remove("new/x.txt")?;
        ws.write("g.txt", "back")?;
        ws.mkdir("d")?;
        assert_eq!(ws.disk_mismatches().await?, [
            "d: on disk, not committed or pending",
            "g.txt: on disk, not committed or pending",
            "n.txt: a file expected, not on disk",
            "new/x.txt: a file expected, not on disk",
        ]);
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
        Ok(())
    }

    /// What the merge deleted is gone from what pending changes are made on top of, so an ignored file written where it
    /// was is untracked and left out, as `refresh_pending` leaves it, unlike one written where a pending delete is.
    #[tokio::test]
    async fn an_ignored_file_written_where_it_deleted_one_is_left_out() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&tree(), &tree(), &tree().without("tracked.log").without("build")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["build/: Delete", "build/keep.txt: Delete", "tracked.log: Delete"]);
        ws.write("tracked.log", "again")?;
        ws.write("build/keep.txt", "again")?;
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, Vec::<String>::new());
        Ok(())
    }

    /// Everything in a folder the merge deleted needs a delete of its own, as everything in one deleted by hand has.
    #[tokio::test]
    async fn a_folder_deleted_without_what_it_held() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        let merged_files = ws.active_merge().await?.unwrap().merged_files().iter()
            .filter(|merged_file| !merged_file.path.is_under(&rp("d")))
            .cloned()
            .collect();
        set_merged(&ws, merged_files).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            r#"d/e/f.txt: File("f") expected, not on disk"#,
            "d/e: Dir expected, not on disk",
            "d/e: expected in d, but nothing is expected there",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn the_message_lists_what_is_merged() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("local.txt", "local")?;
        let err = ws.check_disk().await.expect_err("the disk doesn't match");
        assert_eq!(err.to_string(), [
            "The pending changes don't describe what's on disk:",
            "local.txt: on disk, not committed or pending",
            "pending:",
            "",
            "merged:",
            "a/b.txt: Changed",
            "d/: Delete",
            "d/e/: Delete",
            "d/e/f.txt: Delete",
            "g.txt: Delete",
            "n.txt: Add",
            "new/: Add",
            "new/x.txt: Add",
        ].join("\n"));
        Ok(())
    }
}

/// What the operations give from ordinary edits always matches.
mod what_the_operations_give {
    use super::*;

    /// Edits the disk, as a person or a tool would.
    fn edit(ws: &TestWorkspace, case: &str) -> Result<(), anyhow::Error> {
        match case {
            "nothing" => {},
            "a file edited" => ws.write("a/b.txt", "changed")?,
            "a file written again the same" => ws.write("a/b.txt", "b")?,
            "a file added" => ws.write("h.txt", "h")?,
            "a folder added" => { ws.write("new/x.txt", "x")?; ws.write("new/deep/y.txt", "y")?; ws.mkdir("new/empty")? },
            "an empty folder added" => ws.mkdir("new")?,
            "a file deleted" => ws.remove("g.txt")?,
            "a folder deleted" => ws.remove("d")?,
            "an empty folder deleted" => ws.remove("empty")?,
            "a file made a folder" => { ws.remove("g.txt")?; ws.write("g.txt/x.txt", "x")? },
            "a folder made a file" => { ws.remove("d")?; ws.write("d", "d")? },
            "a file renamed" => ws.rename("g.txt", "h.txt")?,
            "a folder renamed" => ws.rename("d", "d2")?,
            "a file moved into a folder" => ws.rename("g.txt", "a/g.txt")?,
            "ignored files added" => { ws.write("x.log", "x")?; ws.write("a/y.log", "y")?; ws.write("build/out.bin", "o")?; ws.write("a/build/deep/z", "z")? },
            "a tracked file a rule matches edited" => ws.write("tracked.log", "changed")?,
            "a tracked file a rule matches deleted" => ws.remove("tracked.log")?,
            "a tracked file in an ignored folder deleted" => ws.remove("build/keep.txt")?,
            "a tracked file a rule matches replaced" => { ws.remove("tracked.log")?; ws.write("tracked.log", "new")? },
            "a rule removed" => { ws.write("x.log", "x")?; ws.write(".pvcsignore", "build/\n")? },
            "everything at once" => {
                ws.write("a/b.txt", "changed")?;
                ws.remove("a/c.txt")?;
                ws.rename("d", "d2")?;
                ws.write("d2/e/new.txt", "new")?;
                ws.write("x.log", "x")?;
                ws.remove("empty")?;
                ws.write("empty", "now a file")?;
            },
            _ => panic!("No edit {case:?}"),
        }
        Ok(())
    }

    #[rstest]
    #[case::nothing("nothing")]
    #[case::a_file_edited("a file edited")]
    #[case::a_file_written_again_the_same("a file written again the same")]
    #[case::a_file_added("a file added")]
    #[case::a_folder_added("a folder added")]
    #[case::an_empty_folder_added("an empty folder added")]
    #[case::a_file_deleted("a file deleted")]
    #[case::a_folder_deleted("a folder deleted")]
    #[case::an_empty_folder_deleted("an empty folder deleted")]
    #[case::a_file_made_a_folder("a file made a folder")]
    #[case::a_folder_made_a_file("a folder made a file")]
    #[case::a_file_renamed("a file renamed")]
    #[case::a_folder_renamed("a folder renamed")]
    #[case::a_file_moved_into_a_folder("a file moved into a folder")]
    #[case::ignored_files_added("ignored files added")]
    #[case::a_tracked_file_a_rule_matches_edited("a tracked file a rule matches edited")]
    #[case::a_tracked_file_a_rule_matches_deleted("a tracked file a rule matches deleted")]
    #[case::a_tracked_file_in_an_ignored_folder_deleted("a tracked file in an ignored folder deleted")]
    #[case::a_tracked_file_a_rule_matches_replaced("a tracked file a rule matches replaced")]
    #[case::a_rule_removed("a rule removed")]
    #[case::everything_at_once("everything at once")]
    #[tokio::test]
    async fn after_refresh_pending(#[case] case: &str) -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        edit(&ws, case)?;
        refresh_pending(&ws.dir).await?;
        ws.check_disk().await?;

        // And once it's all undone
        undo(ws.dir.clone()).await?;
        ws.check_disk().await?;
        assert_eq!(ws.pending().await?, Vec::<String>::new());
        Ok(())
    }

    /// Edits the disk and tells the operation that records it, as the GUI's watcher does.
    async fn edit_and_record(ws: &TestWorkspace, case: &str) -> Result<(), anyhow::Error> {
        match case {
            "a file renamed" => renamed(ws, "g.txt", "h.txt").await?,
            "a folder renamed" => renamed(ws, "d", "d2").await?,
            "a file renamed in a renamed folder" => { renamed(ws, "d", "d2").await?; renamed(ws, "d2/e/f.txt", "d2/e/f2.txt").await? },
            "a folder renamed in a renamed folder" => { renamed(ws, "d", "d2").await?; renamed(ws, "d2/e", "d2/e2").await? },
            "a file renamed and changed" => { renamed(ws, "g.txt", "h.txt").await?; changed(ws, "h.txt", "changed").await? },
            "a file renamed back" => { renamed(ws, "g.txt", "h.txt").await?; renamed(ws, "h.txt", "g.txt").await? },
            "a file moved to another folder" => renamed(ws, "g.txt", "a/g.txt").await?,
            "a file renamed to a backup and written again" => { renamed(ws, "g.txt", "g.txt.bak").await?; ws.write("g.txt", "new")?; add(ws, "g.txt").await? },
            "a new file renamed over a committed one" => { ws.write("g.tmp", "new")?; add(ws, "g.tmp").await?; renamed(ws, "g.tmp", "g.txt").await? },
            "a renamed file deleted" => { renamed(ws, "g.txt", "h.txt").await?; removed(ws, "h.txt").await? },
            "a file deleted in a renamed folder" => { renamed(ws, "d", "d2").await?; removed(ws, "d2/e/f.txt").await? },
            "a renamed folder deleted" => { renamed(ws, "d", "d2").await?; removed(ws, "d2").await? },
            "a folder deleted" => removed(ws, "d").await?,
            "a folder deleted and made again" => { removed(ws, "d").await?; ws.write("d/new.txt", "new")?; add(ws, "d").await? },
            "a file made a folder" => { removed(ws, "g.txt").await?; ws.write("g.txt/x.txt", "x")?; add(ws, "g.txt").await? },
            "a folder made a file" => { removed(ws, "d").await?; ws.write("d", "d")?; add(ws, "d").await? },
            "a folder added" => { ws.write("new/x.txt", "x")?; ws.mkdir("new/empty")?; add(ws, "new").await? },
            "a file added in a renamed folder" => { renamed(ws, "d", "d2").await?; ws.write("d2/e/new.txt", "new")?; add(ws, "d2/e/new.txt").await? },
            "a file changed in a renamed folder" => { renamed(ws, "d", "d2").await?; changed(ws, "d2/e/f.txt", "changed").await? },
            _ => panic!("No edit {case:?}"),
        }
        Ok(())
    }

    #[rstest]
    #[case::a_file_renamed("a file renamed")]
    #[case::a_folder_renamed("a folder renamed")]
    #[case::a_file_renamed_in_a_renamed_folder("a file renamed in a renamed folder")]
    #[case::a_folder_renamed_in_a_renamed_folder("a folder renamed in a renamed folder")]
    #[case::a_file_renamed_and_changed("a file renamed and changed")]
    #[case::a_file_renamed_back("a file renamed back")]
    #[case::a_file_moved_to_another_folder("a file moved to another folder")]
    #[case::a_file_renamed_to_a_backup_and_written_again("a file renamed to a backup and written again")]
    #[case::a_new_file_renamed_over_a_committed_one("a new file renamed over a committed one")]
    #[case::a_renamed_file_deleted("a renamed file deleted")]
    #[case::a_file_deleted_in_a_renamed_folder("a file deleted in a renamed folder")]
    #[case::a_renamed_folder_deleted("a renamed folder deleted")]
    #[case::a_folder_deleted("a folder deleted")]
    #[case::a_folder_deleted_and_made_again("a folder deleted and made again")]
    #[case::a_file_made_a_folder("a file made a folder")]
    #[case::a_folder_made_a_file("a folder made a file")]
    #[case::a_folder_added("a folder added")]
    #[case::a_file_added_in_a_renamed_folder("a file added in a renamed folder")]
    #[case::a_file_changed_in_a_renamed_folder("a file changed in a renamed folder")]
    #[tokio::test]
    async fn as_the_watcher_records_it(#[case] case: &str) -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        edit_and_record(&ws, case).await?;
        ws.check_disk().await?;

        undo(ws.dir.clone()).await?;
        ws.check_disk().await?;
        assert_eq!(ws.pending().await?, Vec::<String>::new());
        Ok(())
    }

    // Undoing an added folder keeps the ignored files in it, so the folder stays, with nothing pending, until anything
    // looks again
    #[tokio::test]
    async fn an_undone_folder_left_holding_only_ignored_files() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("new/n.txt", "n")?;
        ws.write("new/x.log", "ignored")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/n.txt: Add"]);
        ws.check_disk().await?;

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_mismatches().await?, ["new: on disk, not committed or pending"]);
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["new/: Add"]);
        ws.check_disk().await?;
        Ok(())
    }

    // A rename is only seen as one in the GUI, so refresh_pending gives the same disk as a delete and an add
    #[tokio::test]
    async fn a_rename_and_what_refresh_pending_gives_for_it() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        renamed(&ws, "d", "d2").await?;
        assert_eq!(ws.pending().await?, ["d2/: Renamed from d/"]);
        ws.check_disk().await?;

        PendingFile::all().delete().exec(&mut open_workspace_db(&ws.dir).await?).await?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["d/: Delete", "d/e/: Delete", "d/e/f.txt: Delete", "d2/: Add", "d2/e/: Add", "d2/e/f.txt: Add"]);
        ws.check_disk().await?;
        Ok(())
    }
}

/// Each way the rows can be wrong is reported, written by hand on a workspace that's otherwise clean.
mod what_s_reported {
    use super::*;

    #[tokio::test]
    async fn a_new_file_or_folder_nothing_records() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("h.txt", "h")?;
        ws.write("new/x.txt", "x")?;
        assert_eq!(ws.disk_mismatches().await?, [
            "h.txt: on disk, not committed or pending",
            "new/x.txt: on disk, not committed or pending",
            "new: on disk, not committed or pending",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn an_added_folder_whose_contents_aren_t_added() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("new/x.txt", "x")?;
        row(&ws, "new", PendingFileType::Add, DIR).await?;
        assert_eq!(ws.disk_mismatches().await?, ["new/x.txt: on disk, not committed or pending"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_add_of_what_isn_t_there() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        row(&ws, "h.txt", PendingFileType::Add, FILE).await?;
        row(&ws, "new", PendingFileType::Add, DIR).await?;
        ws.write("new", "a file")?;
        assert_eq!(ws.disk_mismatches().await?, [
            "h.txt: a file expected, not on disk",
            r#"new: Dir expected, File("a file") on disk"#,
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn an_edit_nothing_records() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("a/b.txt", "changed")?;
        assert_eq!(ws.disk_mismatches().await?, [r#"a/b.txt: File("b") expected, File("changed") on disk"#]);
        Ok(())
    }

    #[tokio::test]
    async fn a_change_of_the_wrong_kind() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.remove("g.txt")?;
        ws.mkdir("g.txt")?;
        row(&ws, "g.txt", PendingFileType::Changed { changed_file_id: ids["g.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, ["g.txt: a file expected, Dir on disk"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_changed_that_s_still_a_folder() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        row(&ws, "a", PendingFileType::Changed { changed_file_id: ids["a"] }, DIR).await?;
        assert_eq!(ws.disk_mismatches().await?, ["a: Changed, but it's a folder, as committed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_delete_nothing_records() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.remove("g.txt")?;
        ws.remove("empty")?;
        assert_eq!(ws.disk_mismatches().await?, [
            "empty: Dir expected, not on disk",
            r#"g.txt: File("g") expected, not on disk"#,
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_delete_of_what_s_still_there() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        row(&ws, "g.txt", PendingFileType::Delete { delete_file_id: ids["g.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, ["g.txt: on disk, not committed or pending"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_delete_of_the_wrong_kind_or_at_the_wrong_path() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.remove("g.txt")?;
        ws.remove("a/c.txt")?;
        row(&ws, "g.txt", PendingFileType::Delete { delete_file_id: ids["g.txt"] }, DIR).await?;
        row(&ws, "c.txt", PendingFileType::Delete { delete_file_id: ids["a/c.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            "c.txt: Delete names a/c.txt, which is at a/c.txt",
            "g.txt: Delete of a folder, but it's a file",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_deleted_without_what_was_in_it() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.remove("d")?;
        row(&ws, "d", PendingFileType::Delete { delete_file_id: ids["d"] }, DIR).await?;
        row(&ws, "d/e", PendingFileType::Delete { delete_file_id: ids["d/e"] }, DIR).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            r#"d/e/f.txt: File("f") expected, not on disk"#,
            "d/e/f.txt: expected in d/e, but nothing is expected there",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_made_a_file_without_deleting_what_was_in_it() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.remove("d")?;
        ws.write("d", "d")?;
        row(&ws, "d", PendingFileType::Changed { changed_file_id: ids["d"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            r#"d/e/f.txt: File("f") expected, not on disk"#,
            "d/e: Dir expected, not on disk",
            "d/e: expected in d, but a file is expected there",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_rename_nothing_records() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.rename("g.txt", "h.txt")?;
        assert_eq!(ws.disk_mismatches().await?, [
            r#"g.txt: File("g") expected, not on disk"#,
            "h.txt: on disk, not committed or pending",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_rename_of_what_isn_t_renamed() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        row(&ws, "d2", PendingFileType::Renamed { renamed_file_id: ids["d"] }, DIR).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            "d/e/f.txt: on disk, not committed or pending",
            "d/e: on disk, not committed or pending",
            "d2/e/f.txt: File(\"f\") expected, not on disk",
            "d2/e: Dir expected, not on disk",
            "d2: Dir expected, not on disk",
            "d: on disk, not committed or pending",
        ]);
        Ok(())
    }

    // Renames are in place: one to another folder is a delete and an add
    #[tokio::test]
    async fn a_rename_to_another_folder() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.rename("g.txt", "a/g.txt")?;
        row(&ws, "a/g.txt", PendingFileType::Renamed { renamed_file_id: ids["g.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            "a/g.txt: Renamed names g.txt, which is at g.txt",
            "a/g.txt: on disk, not committed or pending",
            r#"g.txt: File("g") expected, not on disk"#,
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_rename_of_the_wrong_kind() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.rename("g.txt", "h.txt")?;
        row(&ws, "h.txt", PendingFileType::Renamed { renamed_file_id: ids["g.txt"] }, DIR).await?;
        assert_eq!(ws.disk_mismatches().await?, ["h.txt: Renamed of a folder, but it's a file"]);
        Ok(())
    }

    // An unchanged rename keeps what's committed; a changed one takes what's on disk
    #[tokio::test]
    async fn a_renamed_file_changed() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.rename("g.txt", "h.txt")?;
        ws.write("h.txt", "changed")?;
        row(&ws, "h.txt", PendingFileType::Renamed { renamed_file_id: ids["g.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [r#"h.txt: File("g") expected, File("changed") on disk"#]);

        PendingFile::all().delete().exec(&mut open_workspace_db(&ws.dir).await?).await?;
        row(&ws, "h.txt", PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: ids["g.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
        Ok(())
    }

    #[tokio::test]
    async fn a_file_id_that_isn_t_committed() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("h.txt", "h")?;
        row(&ws, "h.txt", PendingFileType::Changed { changed_file_id: FileId::default() }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            "h.txt: Changed names a file or folder that isn't committed",
            "h.txt: on disk, not committed or pending",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn two_rows_naming_one_file() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.rename("g.txt", "g.txt.bak")?;
        ws.write("g.txt", "new")?;
        // What an editor's save through a backup used to give
        row(&ws, "g.txt", PendingFileType::Changed { changed_file_id: ids["g.txt"] }, FILE).await?;
        row(&ws, "g.txt.bak", PendingFileType::Renamed { renamed_file_id: ids["g.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            "g.txt.bak: Renamed names g.txt, as g.txt does",
            "g.txt.bak: on disk, not committed or pending",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn an_add_where_something_is_committed() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("g.txt", "changed")?;
        row(&ws, "g.txt", PendingFileType::Add, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            "g.txt: Add, where committed g.txt is",
            r#"g.txt: File("g") expected, File("changed") on disk"#,
        ]);
        Ok(())
    }

    // A file written where a renamed or deleted one was is changed, so the rename becomes a delete and an add
    #[tokio::test]
    async fn an_add_where_something_committed_was() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.rename("g.txt", "g.txt.bak")?;
        ws.write("g.txt", "new")?;
        row(&ws, "g.txt", PendingFileType::Add, FILE).await?;
        row(&ws, "g.txt.bak", PendingFileType::Renamed { renamed_file_id: ids["g.txt"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, [
            "g.txt: Add, where something committed was",
            "g.txt: on disk, not committed or pending",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn ignored_files_that_aren_t_tracked_are_left_out() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("x.log", "x")?;
        ws.write("a/y.log", "y")?;
        ws.write("build/out.bin", "o")?;
        ws.write("new/build/deep/z", "z")?;
        assert_eq!(ws.disk_mismatches().await?, ["new: on disk, not committed or pending"]);
        Ok(())
    }

    #[tokio::test]
    async fn tracked_files_are_checked_whatever_the_rules_say() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        ws.write("tracked.log", "changed")?;
        ws.remove("build/keep.txt")?;
        assert_eq!(ws.disk_mismatches().await?, [
            r#"build/keep.txt: File("keep") expected, not on disk"#,
            r#"tracked.log: File("t") expected, File("changed") on disk"#,
        ]);
        Ok(())
    }

    // As refresh_pending finds it, and add_file records it
    #[tokio::test]
    async fn an_ignored_file_where_a_tracked_one_was_deleted() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        let ids = file_ids(&mut ws).await?;
        ws.remove("tracked.log")?;
        row(&ws, "tracked.log", PendingFileType::Delete { delete_file_id: ids["tracked.log"] }, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());

        ws.write("tracked.log", "new")?;
        assert_eq!(ws.disk_mismatches().await?, ["tracked.log: on disk, not committed or pending"]);
        add(&ws, "tracked.log").await?;
        assert_eq!(ws.pending().await?, ["tracked.log: Changed"]);
        assert_eq!(ws.disk_mismatches().await?, Vec::<String>::new());
        Ok(())
    }

    #[tokio::test]
    async fn an_add_of_an_ignored_file_is_still_checked() -> Result<(), anyhow::Error> {
        let mut ws = clean().await?;
        row(&ws, "x.log", PendingFileType::Add, FILE).await?;
        assert_eq!(ws.disk_mismatches().await?, ["x.log: a file expected, not on disk"]);
        Ok(())
    }
}
