//! `refresh_pending`, which compares the workspace's files with the commit it works from and records what differs as
//! pending changes, as the GUI does when it opens a workspace and `cmd` does before showing the status or committing.

use std::{fs::File, time::{Duration, SystemTime}};

use common::{
    auth::validation::serverurl::ServerUrl,
    db::commit::Commit,
    get_workspace,
    new_workspace,
    open_db,
    open_workspace_db,
    testing::{TestRepo, TestWorkspace, Tree},
    workspace::{op::pending::{MTIME_MARGIN, refresh_pending}, workspace::{Workspace, WorkspaceId}},
};

fn tree() -> Tree {
    Tree::new()
        .file("a/b.txt", "b")
        .file("a/c.txt", "c")
        .file("d/e/f.txt", "f")
        .file("g.txt", "g")
        .dir("empty")
}

async fn refreshed(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    refresh_pending(&ws.dir).await?;
    ws.pending().await
}

/// Sets a file's modification time to `age` before now.
fn set_age(ws: &TestWorkspace, path: &str, age: Duration) -> Result<(), anyhow::Error> {
    File::options().write(true).open(ws.path(path))?.set_modified(SystemTime::now() - age)?;
    Ok(())
}

#[tokio::test]
async fn nothing_changed_gives_nothing_pending() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    assert!(refreshed(&ws).await?.is_empty());
    Ok(())
}

#[rustfmt::skip]
#[rstest::rstest]
#[case::a_new_file(&["new.txt"], &[], &["new.txt: Add"])]
#[case::a_new_file_in_a_committed_folder(&["a/new.txt"], &[], &["a/new.txt: Add"])]
#[case::a_new_empty_folder(&[], &["new"], &["new/: Add"])]
#[case::a_new_folder_with_contents(&["new/x.txt", "new/sub/y.txt"], &["new/sub/empty"], &[
    "new/: Add",
    "new/sub/: Add",
    "new/sub/empty/: Add",
    "new/sub/y.txt: Add",
    "new/x.txt: Add",
])]
#[case::a_new_folder_in_a_committed_empty_folder(&["empty/new/x.txt"], &[], &["empty/new/: Add", "empty/new/x.txt: Add"])]
#[tokio::test]
async fn what_is_new_is_added(#[case] files: &[&str], #[case] folders: &[&str], #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    for path in files { ws.write(path, "new")?; }
    for path in folders { ws.mkdir(path)?; }
    assert_eq!(refreshed(&ws).await?, expected);
    Ok(())
}

#[tokio::test]
async fn an_edited_file_is_changed() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("a/b.txt", "edited")?;
    ws.write("d/e/f.txt", "")?;
    assert_eq!(refreshed(&ws).await?, ["a/b.txt: Changed", "d/e/f.txt: Changed"]);
    Ok(())
}

#[tokio::test]
async fn a_file_written_again_with_the_same_contents_is_not_changed() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("a/b.txt", "b")?;
    set_age(&ws, "g.txt", Duration::ZERO)?;
    assert!(refreshed(&ws).await?.is_empty());
    Ok(())
}

// Same length and modification time as before; only the contents tell
#[tokio::test]
async fn a_file_edited_to_the_same_length_is_changed() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&Tree::new().file("x.txt", "aaaa")).await?;
    ws.write("x.txt", "aaab")?;
    assert_eq!(refreshed(&ws).await?, ["x.txt: Changed"]);
    Ok(())
}

#[rustfmt::skip]
#[rstest::rstest]
#[case::a_file("g.txt", &["g.txt: Delete"])]
#[case::a_file_in_a_folder("a/b.txt", &["a/b.txt: Delete"])]
#[case::an_empty_folder("empty", &["empty/: Delete"])]
#[case::a_folder_with_contents("d", &["d/: Delete", "d/e/: Delete", "d/e/f.txt: Delete"])]
#[case::a_folder_inside_another("d/e", &["d/e/: Delete", "d/e/f.txt: Delete"])]
#[tokio::test]
async fn what_is_gone_is_deleted(#[case] path: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.remove(path)?;
    assert_eq!(refreshed(&ws).await?, expected);
    Ok(())
}

#[tokio::test]
async fn a_file_replaced_by_a_folder() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.remove("g.txt")?;
    ws.write("g.txt/x.txt", "x")?;
    assert_eq!(refreshed(&ws).await?, ["g.txt/: Changed", "g.txt/x.txt: Add"]);
    Ok(())
}

#[tokio::test]
async fn a_folder_replaced_by_a_file() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.remove("d")?;
    ws.write("d", "now a file")?;
    assert_eq!(refreshed(&ws).await?, ["d: Changed", "d/e/: Delete", "d/e/f.txt: Delete"]);
    Ok(())
}

#[tokio::test]
async fn every_kind_of_change_at_once()-> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("a/b.txt", "edited")?;
    ws.remove("a/c.txt")?;
    ws.remove("d")?;
    ws.write("h/i.txt", "i")?;
    ws.write("empty/j.txt", "j")?;
    assert_eq!(refreshed(&ws).await?, [
        "a/b.txt: Changed",
        "a/c.txt: Delete",
        "d/: Delete",
        "d/e/: Delete",
        "d/e/f.txt: Delete",
        "empty/j.txt: Add",
        "h/: Add",
        "h/i.txt: Add",
    ]);
    Ok(())
}

#[tokio::test]
async fn refreshing_again_changes_nothing() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("a/b.txt", "edited")?;
    ws.remove("d")?;
    ws.write("h/i.txt", "i")?;
    let first = refreshed(&ws).await?;
    assert_eq!(refreshed(&ws).await?, first);
    Ok(())
}

#[tokio::test]
async fn on_a_branch_with_no_commits_everything_is_added() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::new().await?;
    ws.write("a/b.txt", "b")?;
    ws.mkdir("empty")?;
    assert_eq!(refreshed(&ws).await?, ["a/: Add", "a/b.txt: Add", "empty/: Add"]);
    Ok(())
}

mod ignored {
    use super::*;

    #[tokio::test]
    async fn untracked_ignored_files_and_folders_are_left_out() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree().file(".pvcsignore", "*.log\nbuild/\n")).await?;
        ws.write("debug.log", "log")?;
        ws.write("a/deep/debug.log", "log")?;
        ws.write("build/out.bin", "out")?;
        ws.write("a/build/out.bin", "out")?;
        ws.write("kept.txt", "kept")?;
        assert_eq!(refreshed(&ws).await?, ["a/deep/: Add", "kept.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_pvcsignore_written_since_the_commit_applies() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/.pvcsignore", "*.tmp")?;
        ws.write("a/x.tmp", "x")?;
        ws.write("x.tmp", "x")?;
        assert_eq!(refreshed(&ws).await?, ["a/.pvcsignore: Add", "x.tmp: Add"]);
        Ok(())
    }

    // Ignoring only keeps out what isn't tracked
    #[tokio::test]
    async fn a_tracked_file_that_is_ignored_is_still_followed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()
            .file("app.log", "log")
            .file("old.log", "log")
            .file("build/out.bin", "out")
            .file("build/gone.bin", "gone")
        ).await?;
        ws.write(".pvcsignore", "*.log\nbuild/\n")?;
        ws.write("app.log", "more log")?;
        ws.remove("old.log")?;
        ws.write("build/out.bin", "rebuilt")?;
        ws.remove("build/gone.bin")?;
        ws.write("build/new.bin", "new")?;
        ws.write("new.log", "log")?;
        assert_eq!(refreshed(&ws).await?, [
            ".pvcsignore: Add",
            "app.log: Changed",
            "build/gone.bin: Delete",
            "build/out.bin: Changed",
            "old.log: Delete",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_pending_add_that_is_ignored_now_is_dropped() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("x.tmp", "x")?;
        ws.write("tmp/y.txt", "y")?;
        assert_eq!(refreshed(&ws).await?, ["tmp/: Add", "tmp/y.txt: Add", "x.tmp: Add"]);

        ws.write(".pvcsignore", "*.tmp\ntmp/\n")?;
        assert_eq!(refreshed(&ws).await?, [".pvcsignore: Add"]);
        Ok(())
    }
}

mod modification_time {
    use super::*;

    const MINUTE: jiff::SignedDuration = jiff::SignedDuration::from_mins(1);

    /// Sets the working commit's time (the server's clock) and the workspace's `files_matched_at` (this computer's), each
    /// as an offset from now.
    async fn set_times(ws: &mut TestWorkspace, commit: jiff::SignedDuration, files_matched: jiff::SignedDuration) -> Result<(), anyhow::Error> {
        let commit_id = ws.working_commit().await?.ok_or_else(|| anyhow::anyhow!("No working commit"))?;
        let now = jiff::Timestamp::now();
        Commit::update_by_commit_id(commit_id).creation_time(now + commit).exec(&mut open_db(&ws.dir).await?).await?;
        Workspace::update_by_workspace_id(WorkspaceId::default())
            .files_matched_at(now + files_matched)
            .exec(&mut open_workspace_db(&ws.dir).await?).await?;
        Ok(())
    }

    // Only a file modified since then is read: one that's older is taken to be as committed
    #[tokio::test]
    async fn a_file_older_than_its_commit_and_the_workspace_s_files_is_not_read() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/b.txt", "edited")?;
        set_age(&ws, "a/b.txt", Duration::from_secs(2 * 60 * 60))?;
        ws.write("g.txt", "edited")?;
        assert_eq!(refreshed(&ws).await?, ["g.txt: Changed"]);
        Ok(())
    }

    // File systems store modification times coarsely (2 s on FAT), so an edit made just after the workspace's files
    // matched can be given a time no later than that: anything modified within the margin before it is read too
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::just_after(Duration::from_secs(10 * 60 - 1), true)]
    #[case::within_the_margin_before(Duration::from_secs(10 * 60 + 1), true)]
    #[case::beyond_the_margin_before(Duration::from_secs(10 * 60 + 3), false)]
    #[tokio::test]
    async fn a_file_modified_just_before_the_files_matched_is_read(#[case] file_age: Duration, #[case] read: bool) -> Result<(), anyhow::Error> {
        assert_eq!(MTIME_MARGIN, jiff::SignedDuration::from_secs(2));
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        set_times(&mut ws, -MINUTE * 10, -MINUTE * 10).await?;
        ws.write("a/b.txt", "edited")?;
        set_age(&ws, "a/b.txt", file_age)?;
        let expected: &[&str] = if read { &["a/b.txt: Changed"] } else { &[] };
        assert_eq!(refreshed(&ws).await?, expected);
        Ok(())
    }

    // The commit's time is the server's clock and a file's is this computer's. A server whose clock is ahead used to
    // make every edit within that gap after the workspace moved to the commit invisible, as did a commit's upload
    // taking that long, since the server takes the time once it has arrived
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::the_server_s_clock_ahead(MINUTE * 10, -MINUTE / 12, Duration::ZERO, true)]
    #[case::the_server_s_clock_behind(-MINUTE * 10, -MINUTE / 12, Duration::from_secs(5 * 60), true)]
    #[case::older_than_both(MINUTE * 10, -MINUTE * 10, Duration::from_secs(20 * 60), false)]
    #[case::older_than_both_the_other_way(-MINUTE * 10, MINUTE * 10, Duration::from_secs(20 * 60), false)]
    #[tokio::test]
    async fn the_earlier_of_the_two_times_counts(#[case] commit: jiff::SignedDuration, #[case] files_matched: jiff::SignedDuration, #[case] file_age: Duration, #[case] read: bool) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        set_times(&mut ws, commit, files_matched).await?;
        ws.write("a/b.txt", "edited")?;
        set_age(&ws, "a/b.txt", file_age)?;
        let expected: &[&str] = if read { &["a/b.txt: Changed"] } else { &[] };
        assert_eq!(refreshed(&ws).await?, expected);
        Ok(())
    }

    // A file that's now a folder, or the other way round, needs nothing read to tell
    #[tokio::test]
    async fn a_file_that_changed_kind_is_changed_however_old() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        set_times(&mut ws, MINUTE * 10, MINUTE * 10).await?;
        ws.remove("g.txt")?;
        ws.mkdir("g.txt")?;
        ws.remove("empty")?;
        ws.write("empty", "now a file")?;
        assert_eq!(refreshed(&ws).await?, ["empty: Changed", "g.txt/: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_new_workspace_s_files_match_from_when_it_was_made() -> Result<(), anyhow::Error> {
        let dir = tempfile::tempdir()?;
        let repo = TestRepo::in_workspace(dir.path()).await?;
        let before = jiff::Timestamp::now();
        let mut workspace_db = new_workspace(dir.path(), &repo.user_id, &ServerUrl::new("127.0.0.1:1")?).await?;
        let after = jiff::Timestamp::now();
        let files_matched_at = get_workspace(&mut workspace_db).await?.files_matched_at;
        assert!(before <= files_matched_at && files_matched_at <= after, "{before} <= {files_matched_at} <= {after}");
        Ok(())
    }
}

/// With changes already pending, as the GUI's watcher records them, `refresh_pending` records only what it finds that
/// they don't describe.
mod with_changes_pending {
    use common::workspace::op::{addfile::add_file, changefile::change_file, deletefile::delete_file, pending::update_pending_file_to_be_committed, renamefile::rename_file, undo::undo};

    use super::*;

    async fn renamed(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
        ws.rename(from, to)?;
        rename_file(&ws.dir, &from.to_string(), to.to_string()).await
    }

    async fn added(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        add_file(&ws.dir, &ws.path(path), path.to_string()).await
    }

    async fn deleted(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        ws.remove(path)?;
        delete_file(&ws.dir, &ws.path(path)).await
    }

    async fn not_to_be_committed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        update_pending_file_to_be_committed(&ws.dir, false, path.to_string()).await
    }

    /// Undoes everything, and checks that gives back the committed tree.
    async fn undone(ws: &TestWorkspace) -> Result<(), anyhow::Error> {
        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    /// Refreshes, and checks the pending changes describe the disk.
    async fn refreshed_and_checked(ws: &mut TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
        let pending = refreshed(ws).await?;
        ws.check_disk().await?;
        Ok(pending)
    }

    #[tokio::test]
    async fn a_renamed_file_is_still_renamed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "h.txt").await?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["h.txt: Renamed from g.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_folder_is_still_renamed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "d", "d2").await?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["d2/: Renamed from d/"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_edited_since_is_renamed_and_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a/b.txt", "a/b2.txt").await?;
        ws.write("a/b2.txt", "edited")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["a/b2.txt: RenamedAndChanged from a/b.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_added_file_renamed_since_is_added_where_it_is() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        add_file(&ws.dir, &ws.path("new.txt"), "new.txt".to_string()).await?;
        ws.rename("new.txt", "new2.txt")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["new2.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_file_written_again_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("g.txt")?;
        delete_file(&ws.dir, &ws.path("g.txt")).await?;
        ws.write("g.txt", "new")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_file_put_back_as_it_was_is_not_pending() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("g.txt")?;
        delete_file(&ws.dir, &ws.path("g.txt")).await?;
        ws.write("g.txt", "g")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, Vec::<String>::new());
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_deleted_since_is_deleted() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "h.txt").await?;
        ws.remove("h.txt")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt: Delete"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_renamed_back_is_not_pending() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "h.txt").await?;
        ws.rename("h.txt", "g.txt")?;
        assert!(refreshed_and_checked(&mut ws).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_new_file_at_a_renamed_file_s_old_path_makes_the_rename_an_add() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "h.txt").await?;
        ws.write("g.txt", "new")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt: Changed", "h.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_made_a_folder_is_renamed_and_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "h.txt").await?;
        ws.remove("h.txt")?;
        ws.write("h.txt/x.txt", "x")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["h.txt/: RenamedAndChanged from g.txt/", "h.txt/x.txt: Add"]);
        undone(&ws).await
    }

    #[tokio::test]
    async fn a_renamed_folder_made_a_file_is_renamed_and_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "d", "d2").await?;
        ws.remove("d2")?;
        ws.write("d2", "x")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["d2: RenamedAndChanged from d", "d2/e/: Delete", "d2/e/f.txt: Delete"]);
        undone(&ws).await
    }

    #[tokio::test]
    async fn a_file_edited_in_a_renamed_folder_is_changed_there() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "d", "d2").await?;
        ws.write("d2/e/f.txt", "edited")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["d2/: Renamed from d/", "d2/e/f.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_written_in_a_renamed_folder_is_added_there() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "d", "d2").await?;
        ws.write("d2/new.txt", "new")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["d2/: Renamed from d/", "d2/new.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_removed_from_a_renamed_folder_is_deleted_there() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "d", "d2").await?;
        ws.remove("d2/e")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["d2/: Renamed from d/", "d2/e/: Delete", "d2/e/f.txt: Delete"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_added_file_made_a_folder_is_an_added_folder() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new", "new")?;
        added(&ws, "new").await?;
        ws.remove("new")?;
        ws.write("new/x.txt", "x")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["new/: Add", "new/x.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_added_folder_made_a_file_is_an_added_file() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/x.txt", "x")?;
        added(&ws, "new").await?;
        ws.remove("new")?;
        ws.write("new", "new")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["new: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_file_made_a_folder_is_a_changed_folder() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("g.txt", "edited")?;
        change_file(&ws.dir, &ws.path("g.txt")).await?;
        ws.remove("g.txt")?;
        ws.write("g.txt/x.txt", "x")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt/: Changed", "g.txt/x.txt: Add"]);
        undone(&ws).await
    }

    #[tokio::test]
    async fn a_file_made_a_folder_then_a_file_again_as_committed_is_not_pending() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("g.txt")?;
        ws.mkdir("g.txt")?;
        added(&ws, "g.txt").await?;
        ws.remove("g.txt")?;
        ws.write("g.txt", "g")?;
        assert!(refreshed_and_checked(&mut ws).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_file_made_a_folder_then_a_file_again_with_other_contents_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("g.txt")?;
        ws.mkdir("g.txt")?;
        added(&ws, "g.txt").await?;
        ws.remove("g.txt")?;
        ws.write("g.txt", "edited")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_made_a_file_then_a_folder_again_as_committed_is_not_pending() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "d").await?;
        ws.write("d", "x")?;
        added(&ws, "d").await?;
        ws.remove("d")?;
        ws.write("d/e/f.txt", "f")?;
        assert!(refreshed_and_checked(&mut ws).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_folder_made_again_with_nothing_in_it_is_changed_only_inside() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "d").await?;
        ws.mkdir("d")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["d/e/: Delete", "d/e/f.txt: Delete"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_folder_written_as_a_file_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "d").await?;
        ws.write("d", "x")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["d: Changed", "d/e/: Delete", "d/e/f.txt: Delete"]);
        undone(&ws).await
    }

    #[tokio::test]
    async fn a_deleted_file_written_again_keeps_whether_it_is_to_be_committed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "g.txt").await?;
        not_to_be_committed(&ws, "g.txt").await?;
        ws.write("g.txt", "new")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt: Changed (not to be committed)"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_edited_since_keeps_whether_it_is_to_be_committed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "h.txt").await?;
        not_to_be_committed(&ws, "h.txt").await?;
        ws.write("h.txt", "edited")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["h.txt: RenamedAndChanged from g.txt (not to be committed)"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_file_written_again_with_an_old_time_is_still_read() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "g.txt").await?;
        ws.write("g.txt", "new")?;
        // As a copy that keeps its time, from before the workspace's files were last matched
        set_age(&ws, "g.txt", Duration::from_secs(2 * 60 * 60))?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_made_a_folder_then_a_file_again_with_an_old_time_is_still_read() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("g.txt")?;
        ws.mkdir("g.txt")?;
        added(&ws, "g.txt").await?;
        ws.remove("g.txt")?;
        ws.write("g.txt", "edited")?;
        set_age(&ws, "g.txt", Duration::from_secs(2 * 60 * 60))?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["g.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_ignored_file_at_a_renamed_file_s_old_path_makes_the_rename_an_add() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new().file(".pvcsignore", "*.log").file("debug.log", "tracked")).await?;
        renamed(&ws, "debug.log", "debug.txt").await?;
        ws.write("debug.log", "new")?;
        assert_eq!(refreshed_and_checked(&mut ws).await?, ["debug.log: Changed", "debug.txt: Add"]);
        Ok(())
    }
}
