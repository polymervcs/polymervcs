//! `rename_file`, which the GUI's watcher calls where the file system reports a rename as a pair of events (on
//! Windows). A pending rename keeps the folder of its new path and only names what it was renamed from, so a rename
//! within a folder is recorded as one, and a move to another folder as a delete and an add.

use common::{
    testing::{TestWorkspace, Tree},
    workspace::op::{renamefile::rename_file, undo::undo},
};

fn tree() -> Tree {
    Tree::new()
        .file("a/e.txt", "e")
        .file("a/sub/s.txt", "s")
        .file("dir/x.txt", "x")
        .file("top.txt", "t")
}

/// Renames on disk, then tells `rename_file`, as the watcher does
async fn rename(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &from.to_string(), to.to_string()).await
}

#[tokio::test]
async fn a_rename_within_a_folder_is_a_rename() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    rename(&ws, "a/e.txt", "a/e2.txt").await?;
    assert_eq!(ws.pending().await?, ["a/e2.txt: Renamed from a/e.txt"]);

    undo(ws.dir.clone()).await?;
    assert_eq!(ws.disk_tree()?, tree());
    assert!(ws.pending().await?.is_empty());
    Ok(())
}

// A move to another folder used to be recorded as a rename, which only keeps the name it was renamed from: undoing it
// then left the file where it was moved to and its old place empty, with nothing pending, and committing it would have
// kept the file at its old path too
#[rustfmt::skip]
#[rstest::rstest]
#[case::a_file_into_a_folder("a/e.txt", "dir/e.txt", &["a/e.txt: Delete", "dir/e.txt: Add"])]
#[case::a_file_out_to_the_top("a/e.txt", "e.txt", &["a/e.txt: Delete", "e.txt: Add"])]
#[case::a_file_from_the_top("top.txt", "dir/top.txt", &["dir/top.txt: Add", "top.txt: Delete"])]
#[case::with_a_new_name("a/e.txt", "dir/e2.txt", &["a/e.txt: Delete", "dir/e2.txt: Add"])]
#[case::a_folder("a/sub", "dir/sub", &["a/sub/: Delete", "a/sub/s.txt: Delete", "dir/sub/: Add", "dir/sub/s.txt: Add"])]
#[tokio::test]
async fn a_move_to_another_folder_is_a_delete_and_an_add(#[case] from: &str, #[case] to: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    rename(&ws, from, to).await?;
    assert_eq!(ws.pending().await?, expected);

    undo(ws.dir.clone()).await?;
    assert_eq!(ws.disk_tree()?, tree());
    assert!(ws.pending().await?.is_empty());
    Ok(())
}

// Moving a renamed file to another folder under its committed name used to drop its pending rename altogether, as if
// it had been renamed back
#[tokio::test]
async fn a_renamed_file_moved_to_another_folder_under_its_old_name() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    rename(&ws, "a/e.txt", "a/e2.txt").await?;
    rename(&ws, "a/e2.txt", "dir/e.txt").await?;
    assert_eq!(ws.pending().await?, ["a/e.txt: Delete", "dir/e.txt: Add"]);

    undo(ws.dir.clone()).await?;
    assert_eq!(ws.disk_tree()?, tree());
    assert!(ws.pending().await?.is_empty());
    Ok(())
}

/// What's pending at a path goes with it, and each change still names the committed file it's based on
mod what_is_pending {
    use common::workspace::op::{addfile::add_file, changefile::change_file, pending::update_pending_file_to_be_committed};

    use super::*;
    use crate::addchangedelete::{as_refreshed, named};

    async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        add_file(&ws.dir, &ws.path(path), path.to_string()).await
    }

    async fn changed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        ws.write(path, "changed")?;
        change_file(&ws.dir, &ws.path(path)).await
    }

    #[tokio::test]
    async fn a_committed_file_is_renamed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "top.txt", "top2.txt").await?;
        assert_eq!(ws.pending().await?, ["top2.txt: Renamed from top.txt"]);
        assert_eq!(named(&mut ws).await?, ["top2.txt -> top.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_added_file_stays_added() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/new.txt", "new")?;
        add(&ws, "a/new.txt").await?;
        rename(&ws, "a/new.txt", "a/new2.txt").await?;
        assert_eq!(ws.pending().await?, ["a/new2.txt: Add"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_file_is_renamed_and_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "a/e.txt").await?;
        rename(&ws, "a/e.txt", "a/e2.txt").await?;
        assert_eq!(ws.pending().await?, ["a/e2.txt: RenamedAndChanged from a/e.txt"]);
        assert_eq!(named(&mut ws).await?, ["a/e2.txt -> a/e.txt"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_renamed_again_is_renamed_from_its_committed_name() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "a/e.txt", "a/e2.txt").await?;
        rename(&ws, "a/e2.txt", "a/e3.txt").await?;
        changed(&ws, "top.txt").await?;
        rename(&ws, "top.txt", "top2.txt").await?;
        rename(&ws, "top2.txt", "top3.txt").await?;
        assert_eq!(ws.pending().await?, ["a/e3.txt: Renamed from a/e.txt", "top3.txt: RenamedAndChanged from top.txt"]);
        assert_eq!(named(&mut ws).await?, ["a/e3.txt -> a/e.txt", "top3.txt -> top.txt"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn whether_it_is_to_be_committed_is_kept() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "a/e.txt").await?;
        ws.write("a/new.txt", "new")?;
        add(&ws, "a/new.txt").await?;
        for path in ["a/e.txt", "a/new.txt"] {
            update_pending_file_to_be_committed(&ws.dir, false, path.to_string()).await?;
        }
        rename(&ws, "a/e.txt", "a/e2.txt").await?;
        rename(&ws, "a/new.txt", "a/new2.txt").await?;
        assert_eq!(ws.pending().await?, [
            "a/e2.txt: RenamedAndChanged from a/e.txt (not to be committed)",
            "a/new2.txt: Add (not to be committed)",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_renamed_back_is_not_pending() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "a/e.txt", "a/e2.txt").await?;
        rename(&ws, "a/e2.txt", "a/e.txt").await?;
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        assert_eq!(ws.disk_tree()?, tree());
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_and_changed_file_renamed_back_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "a/e.txt").await?;
        update_pending_file_to_be_committed(&ws.dir, false, "a/e.txt".to_string()).await?;
        rename(&ws, "a/e.txt", "a/e2.txt").await?;
        rename(&ws, "a/e2.txt", "a/e.txt").await?;
        assert_eq!(ws.pending().await?, ["a/e.txt: Changed (not to be committed)"]);
        assert_eq!(named(&mut ws).await?, ["a/e.txt -> a/e.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, ["a/e.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_folder_s_contents_move_with_it() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "a/e.txt").await?;
        ws.write("a/new.txt", "new")?;
        add(&ws, "a/new.txt").await?;
        rename(&ws, "a/sub/s.txt", "a/sub/s2.txt").await?;
        // Beside the folder, with a name that starts with its name
        ws.write("ab.txt", "new")?;
        add(&ws, "ab.txt").await?;

        rename(&ws, "a", "a2").await?;
        assert_eq!(ws.pending().await?, [
            "a2/: Renamed from a/",
            "a2/e.txt: Changed",
            "a2/new.txt: Add",
            "a2/sub/s2.txt: Renamed from a/sub/s.txt",
            "ab.txt: Add",
        ]);
        assert_eq!(named(&mut ws).await?, ["a2 -> a", "a2/e.txt -> a/e.txt", "a2/sub/s2.txt -> a/sub/s.txt"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_folder_renamed_back_keeps_its_contents_pending() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "a/e.txt").await?;
        rename(&ws, "a", "a2").await?;
        rename(&ws, "a2", "a").await?;
        assert_eq!(ws.pending().await?, ["a/e.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["a/e.txt -> a/e.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn in_a_renamed_folder() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "a", "a2").await?;
        rename(&ws, "a2/e.txt", "a2/e2.txt").await?;
        rename(&ws, "a2/sub", "a2/sub2").await?;
        assert_eq!(ws.pending().await?, [
            "a2/: Renamed from a/",
            "a2/e2.txt: Renamed from a/e.txt",
            "a2/sub2/: Renamed from a/sub/",
        ]);
        assert_eq!(named(&mut ws).await?, ["a2 -> a", "a2/e2.txt -> a/e.txt", "a2/sub2 -> a/sub"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }
}

/// What has no rename to keep track of is a delete and an add, as for a move to another folder
mod ignored_and_untracked {
    use super::*;

    fn tree() -> Tree {
        super::tree().file(".pvcsignore", "*.log\nbuild/\nkeep/*.tmp\n")
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::a_file("top.txt", "top.log", &["top.txt: Delete"])]
    #[case::a_folder("a", "build", &["a/: Delete", "a/e.txt: Delete", "a/sub/: Delete", "a/sub/s.txt: Delete"])]
    #[tokio::test]
    async fn what_is_renamed_to_where_it_is_ignored_is_deleted(#[case] from: &str, #[case] to: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, from, to).await?;
        assert_eq!(ws.pending().await?, expected);
        Ok(())
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::a_file(&["x.log"], "x.log", "x.txt", &["x.txt: Add"])]
    #[case::a_folder(&["build/out.txt", "build/debug.log"], "build", "out", &["out/: Add", "out/out.txt: Add"])]
    #[case::not_yet_pending(&["new.tmp"], "new.tmp", "new.txt", &["new.txt: Add"])]
    #[tokio::test]
    async fn what_is_untracked_is_added(#[case] files: &[&str], #[case] from: &str, #[case] to: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        for file in files { ws.write(file, "x")?; }
        rename(&ws, from, to).await?;
        assert_eq!(ws.pending().await?, expected);
        Ok(())
    }

    // The rules where a folder is now can ignore different things in it
    #[tokio::test]
    async fn what_a_renamed_folder_s_new_name_ignores_is_no_longer_pending() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/x.tmp", "x")?;
        common::workspace::op::addfile::add_file(&ws.dir, &ws.path("new"), "new".to_string()).await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/x.tmp: Add"]);
        rename(&ws, "new", "keep").await?;
        assert_eq!(ws.pending().await?, ["keep/: Add"]);
        rename(&ws, "keep", "new").await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/x.tmp: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn what_a_committed_folder_s_old_name_ignored_is_added() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree().file("keep/k.txt", "k")).await?;
        ws.write("keep/x.tmp", "x")?;
        rename(&ws, "keep", "kept").await?;
        assert_eq!(ws.pending().await?, ["kept/: Renamed from keep/", "kept/x.tmp: Add"]);
        Ok(())
    }
}

/// A rename that replaces what was at the new path, as editors that save by writing a new file and renaming it over
/// the old one do: what was there is deleted, and the file there now is changed or added, as `refresh_pending` gives
mod over_what_was_there {
    use common::workspace::op::{addfile::add_file, deletefile::delete_file};

    use super::*;
    use crate::addchangedelete::{as_refreshed, named};

    async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        add_file(&ws.dir, &ws.path(path), path.to_string()).await
    }

    #[tokio::test]
    async fn a_new_file_over_a_committed_one() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/e.txt.tmp", "new")?;
        add(&ws, "a/e.txt.tmp").await?;
        rename(&ws, "a/e.txt.tmp", "a/e.txt").await?;
        assert_eq!(ws.pending().await?, ["a/e.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["a/e.txt -> a/e.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, ["a/e.txt: Changed"]);
        Ok(())
    }

    // Where the file system reports the delete of what was replaced first
    #[tokio::test]
    async fn a_new_file_over_a_committed_one_reported_deleted() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/e.txt.tmp", "new")?;
        add(&ws, "a/e.txt.tmp").await?;
        delete_file(&ws.dir, &ws.path("a/e.txt")).await?;
        rename(&ws, "a/e.txt.tmp", "a/e.txt").await?;
        assert_eq!(ws.pending().await?, ["a/e.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["a/e.txt -> a/e.txt"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        Ok(())
    }

    #[tokio::test]
    async fn a_committed_file_over_another() -> Result<(), anyhow::Error> {
        let tree = tree().file("other.txt", "o");
        let mut ws = TestWorkspace::with_tree(&tree).await?;
        rename(&ws, "top.txt", "other.txt").await?;
        let expected = ["other.txt: Changed", "top.txt: Delete"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["other.txt -> other.txt", "top.txt -> top.txt"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree);
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_committed_file_over_one_reported_deleted() -> Result<(), anyhow::Error> {
        let tree = tree().file("other.txt", "o");
        let mut ws = TestWorkspace::with_tree(&tree).await?;
        delete_file(&ws.dir, &ws.path("other.txt")).await?;
        rename(&ws, "top.txt", "other.txt").await?;
        assert_eq!(ws.pending().await?, ["other.txt: Changed", "top.txt: Delete"]);
        assert_eq!(named(&mut ws).await?, ["other.txt -> other.txt", "top.txt -> top.txt"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree);
        Ok(())
    }

    #[tokio::test]
    async fn a_committed_file_over_a_new_one() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        add(&ws, "new.txt").await?;
        rename(&ws, "top.txt", "new.txt").await?;
        assert_eq!(ws.pending().await?, ["new.txt: Add", "top.txt: Delete"]);

        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        Ok(())
    }

    // What was renamed to where it's replaced is deleted at its committed path
    #[tokio::test]
    async fn a_committed_file_over_a_renamed_one() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "a/e.txt", "a/e2.txt").await?;
        ws.rename("a/sub/s.txt", "a/s.txt")?;
        rename_file(&ws.dir, &"a/sub/s.txt".to_string(), "a/s.txt".to_string()).await?;
        ws.write("a/e3.txt", "e3")?;
        add(&ws, "a/e3.txt").await?;
        rename(&ws, "a/e3.txt", "a/e2.txt").await?;
        assert_eq!(ws.pending().await?, ["a/e.txt: Delete", "a/e2.txt: Add", "a/s.txt: Add", "a/sub/s.txt: Delete"]);
        assert_eq!(named(&mut ws).await?, ["a/e.txt -> a/e.txt", "a/sub/s.txt -> a/sub/s.txt"]);
        Ok(())
    }
}

/// As editors that save by renaming the file to a backup, then writing it again, do. As git does, a rename only
/// stands while nothing is at its old path: once something is, the committed file is changed there, and what was
/// renamed is added, so no two pending changes name the same committed file
mod renamed_to_a_backup {
    use common::workspace::op::{addfile::add_file, pending::update_pending_file_to_be_committed};

    use super::*;
    use crate::addchangedelete::{as_refreshed, named};

    async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        add_file(&ws.dir, &ws.path(path), path.to_string()).await
    }

    async fn not_to_be_committed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
        update_pending_file_to_be_committed(&ws.dir, false, path.to_string()).await
    }

    async fn saved(ws: &TestWorkspace) -> Result<(), anyhow::Error> {
        rename(ws, "top.txt", "top.txt.bak").await?;
        ws.write("top.txt", "new")?;
        add(ws, "top.txt").await
    }

    #[tokio::test]
    async fn the_file_is_changed_and_the_backup_added() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        saved(&ws).await?;
        let expected = ["top.txt: Changed", "top.txt.bak: Add"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["top.txt -> top.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        saved(&ws).await?;
        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree());
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    // Undoing the backup used to move it back over the new file, losing the change that was kept
    #[tokio::test]
    async fn only_the_backup_undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        saved(&ws).await?;
        not_to_be_committed(&ws, "top.txt").await?;
        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree().file("top.txt", "new"));
        assert_eq!(ws.pending().await?, ["top.txt: Changed (not to be committed)"]);
        Ok(())
    }

    // Undoing the change used to leave the backup renamed from where the committed file was written back
    #[tokio::test]
    async fn only_the_change_undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        saved(&ws).await?;
        not_to_be_committed(&ws, "top.txt.bak").await?;
        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree().file("top.txt.bak", "t"));
        assert_eq!(ws.pending().await?, ["top.txt.bak: Add (not to be committed)"]);
        Ok(())
    }

    // The backup keeps whether the rename was to be committed
    #[tokio::test]
    async fn whether_it_is_to_be_committed_stays_with_the_backup() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "top.txt", "top.txt.bak").await?;
        not_to_be_committed(&ws, "top.txt.bak").await?;
        ws.write("top.txt", "new")?;
        add(&ws, "top.txt").await?;
        assert_eq!(ws.pending().await?, ["top.txt: Changed", "top.txt.bak: Add (not to be committed)"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_backup_is_added() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "top.txt", "top.txt.bak").await?;
        ws.write("top.txt.bak", "changed")?;
        add(&ws, "top.txt.bak").await?;
        assert_eq!(ws.pending().await?, ["top.txt.bak: RenamedAndChanged from top.txt"]);
        ws.write("top.txt", "new")?;
        add(&ws, "top.txt").await?;
        let expected = ["top.txt: Changed", "top.txt.bak: Add"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    // As editors that write a new file and rename it into place do
    #[tokio::test]
    async fn a_new_file_renamed_to_the_old_path() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        rename(&ws, "top.txt", "top.txt.bak").await?;
        ws.write("top.txt.tmp", "new")?;
        add(&ws, "top.txt.tmp").await?;
        rename(&ws, "top.txt.tmp", "top.txt").await?;
        let expected = ["top.txt: Changed", "top.txt.bak: Add"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["top.txt -> top.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    // Saving again renames the file over the backup
    #[tokio::test]
    async fn saved_again() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        saved(&ws).await?;
        rename(&ws, "top.txt", "top.txt.bak").await?;
        ws.write("top.txt", "newer")?;
        add(&ws, "top.txt").await?;
        let expected = ["top.txt: Changed", "top.txt.bak: Add"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["top.txt -> top.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    // What was in a renamed folder is added, and the folder made at its old path is compared with what's committed
    #[tokio::test]
    async fn a_folder() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/e.txt", "changed")?;
        common::workspace::op::changefile::change_file(&ws.dir, &ws.path("a/e.txt")).await?;
        rename(&ws, "a", "a.bak").await?;
        ws.write("a/e.txt", "new")?;
        add(&ws, "a").await?;
        let expected = [
            "a.bak/: Add",
            "a.bak/e.txt: Add",
            "a.bak/sub/: Add",
            "a.bak/sub/s.txt: Add",
            "a/e.txt: Changed",
            "a/sub/: Delete",
            "a/sub/s.txt: Delete",
        ];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["a/e.txt -> a/e.txt", "a/sub -> a/sub", "a/sub/s.txt -> a/sub/s.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }
}
