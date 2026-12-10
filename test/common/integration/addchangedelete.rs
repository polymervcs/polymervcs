//! `add_file`, `change_file` and `delete_file`, which the GUI's watcher calls for each file system event (and
//! `refresh_pending` for each path it finds added, changed or gone). Each records one change on top of what's already
//! pending at the path, so the tests start from every kind of pending change there.
//!
//! What a path ends up as follows what `refresh_pending` gives for the same files, with one difference kept on purpose:
//! a committed file that's written again is changed whatever its contents, since editors often save by replacing a
//! file, and the watcher doesn't read it.

use std::collections::HashMap;

use anyhow::Context;
use common::{
    db::file::FileId,
    open_workspace_db,
    testing::{TestWorkspace, Tree},
    workspace::{
        manytomany::pendingfile::{PendingFile, PendingFileType},
        op::{
            addfile::add_file,
            changefile::change_file,
            deletefile::delete_file,
            pending::{refresh_pending, update_pending_file_to_be_committed},
            renamefile::rename_file,
        },
    },
};
use rstest::rstest;

fn tree() -> Tree {
    Tree::new()
        .file("a/b.txt", "b")
        .file("a/c.txt", "c")
        .file("d/e/f.txt", "f")
        .file("g.txt", "g")
        .dir("empty")
}

async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    add_file(&ws.dir, &ws.path(path), path.to_string()).await
}

async fn change(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    change_file(&ws.dir, &ws.path(path)).await
}

async fn delete(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    delete_file(&ws.dir, &ws.path(path)).await
}

/// Deletes on disk, then tells `delete_file`.
async fn removed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    ws.remove(path)?;
    delete(ws, path).await
}

/// Renames on disk, then tells `rename_file`, as the watcher does on Windows.
async fn renamed(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &from.to_string(), to.to_string()).await
}

async fn not_to_be_committed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    update_pending_file_to_be_committed(&ws.dir, false, path.to_string()).await
}

/// For each pending change that names a committed file or folder, its path and the committed path of what it names:
/// `"a2/b.txt -> a/b.txt"`. Sorted by pending path.
pub(crate) async fn named(ws: &mut TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    let commit_id = ws.working_commit().await?.context("No working commit")?;
    let paths = ws.repo.file_ids(commit_id).await?.into_iter().map(|(path, file_id)| (file_id, path)).collect::<HashMap<FileId, String>>();
    let mut lines = vec![];
    for pending_file in ws.pending_files().await? {
        let file_id = match pending_file.pending_file_type {
            PendingFileType::Add => continue,
            PendingFileType::Changed { changed_file_id: file_id }
            | PendingFileType::Renamed { renamed_file_id: file_id }
            | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id }
            | PendingFileType::Delete { delete_file_id: file_id } => file_id,
        };
        let committed_path = paths.get(&file_id).with_context(|| format!("{} names {file_id:?}, which isn't committed", pending_file.path))?;
        lines.push(format!("{} -> {committed_path}", pending_file.path));
    }
    Ok(lines)
}

/// The pending changes `refresh_pending` gives for what's on disk now, from nothing pending. Leaves them pending.
pub(crate) async fn as_refreshed(ws: &mut TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    PendingFile::all().delete().exec(&mut open_workspace_db(&ws.dir).await?).await?;
    refresh_pending(&ws.dir).await?;
    ws.pending().await
}

mod add_file {
    use super::*;

    #[rustfmt::skip]
    #[rstest]
    #[case::a_new_file(&["h.txt"], &[], "h.txt", &["h.txt: Add"])]
    #[case::a_new_file_in_a_committed_folder(&["a/new.txt"], &[], "a/new.txt", &["a/new.txt: Add"])]
    #[case::a_new_empty_folder(&[], &["new"], "new", &["new/: Add"])]
    #[case::a_new_folder_with_contents(&["new/x.txt", "new/sub/y.txt"], &["new/sub/empty"], "new", &[
        "new/: Add",
        "new/sub/: Add",
        "new/sub/empty/: Add",
        "new/sub/y.txt: Add",
        "new/x.txt: Add",
    ])]
    #[case::a_new_folder_in_a_committed_empty_folder(&["empty/new/x.txt"], &[], "empty/new", &["empty/new/: Add", "empty/new/x.txt: Add"])]
    #[tokio::test]
    async fn what_is_new_is_added(#[case] files: &[&str], #[case] folders: &[&str], #[case] path: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        for path in files { ws.write(path, "new")?; }
        for path in folders { ws.mkdir(path)?; }
        add(&ws, path).await?;
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    // Editors often save by replacing the file, which the watcher sees as one being made
    #[tokio::test]
    async fn a_committed_file_written_again_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("g.txt", "g")?;
        add(&ws, "g.txt").await?;
        assert_eq!(ws.pending().await?, ["g.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["g.txt -> g.txt"]);
        Ok(())
    }

    // Or by deleting it and writing it again
    #[tokio::test]
    async fn a_deleted_file_written_again_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, "a/b.txt").await?;
        assert_eq!(ws.pending().await?, ["a/b.txt: Delete"]);
        ws.write("a/b.txt", "new")?;
        add(&ws, "a/b.txt").await?;
        assert_eq!(ws.pending().await?, ["a/b.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["a/b.txt -> a/b.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, ["a/b.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_change_keeps_whether_it_is_to_be_committed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, "g.txt").await?;
        not_to_be_committed(&ws, "g.txt").await?;
        ws.write("g.txt", "new")?;
        add(&ws, "g.txt").await?;
        assert_eq!(ws.pending().await?, ["g.txt: Changed (not to be committed)"]);

        ws.write("h.txt", "new")?;
        add(&ws, "h.txt").await?;
        not_to_be_committed(&ws, "h.txt").await?;
        add(&ws, "h.txt").await?;
        assert_eq!(ws.pending().await?, ["g.txt: Changed (not to be committed)", "h.txt: Add (not to be committed)"]);
        Ok(())
    }

    #[tokio::test]
    async fn what_is_already_added_or_changed_stays_so() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("g.txt", "changed")?;
        change(&ws, "g.txt").await?;
        ws.write("h.txt", "new")?;
        add(&ws, "h.txt").await?;
        for _ in 0..2 {
            add(&ws, "g.txt").await?;
            add(&ws, "h.txt").await?;
        }
        assert_eq!(ws.pending().await?, ["g.txt: Changed", "h.txt: Add"]);
        assert_eq!(named(&mut ws).await?, ["g.txt -> g.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_written_again_is_renamed_and_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a/b.txt", "a/b2.txt").await?;
        ws.write("a/b2.txt", "new")?;
        add(&ws, "a/b2.txt").await?;
        assert_eq!(ws.pending().await?, ["a/b2.txt: RenamedAndChanged from a/b.txt"]);
        add(&ws, "a/b2.txt").await?;
        assert_eq!(ws.pending().await?, ["a/b2.txt: RenamedAndChanged from a/b.txt"]);
        assert_eq!(named(&mut ws).await?, ["a/b2.txt -> a/b.txt"]);
        Ok(())
    }

    // The base of what's in a renamed folder is found under its committed name
    #[tokio::test]
    async fn in_a_renamed_folder() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a", "a2").await?;
        ws.write("a2/b.txt", "new")?;
        add(&ws, "a2/b.txt").await?;
        ws.write("a2/new.txt", "new")?;
        add(&ws, "a2/new.txt").await?;
        assert_eq!(ws.pending().await?, ["a2/: Renamed from a/", "a2/b.txt: Changed", "a2/new.txt: Add"]);
        assert_eq!(named(&mut ws).await?, ["a2 -> a", "a2/b.txt -> a/b.txt"]);
        Ok(())
    }

    // Seen by the watcher as the folder being made again
    #[tokio::test]
    async fn a_renamed_folder_made_again_stays_renamed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a", "a2").await?;
        add(&ws, "a2").await?;
        assert_eq!(ws.pending().await?, ["a2/: Renamed from a/", "a2/b.txt: Changed", "a2/c.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["a2 -> a", "a2/b.txt -> a/b.txt", "a2/c.txt -> a/c.txt"]);
        Ok(())
    }

    // A folder that's committed is never added. Moved to the bin and back, say: what's in it is written again
    #[tokio::test]
    async fn a_deleted_folder_made_again_is_not_added() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.rename("d", "bin")?;
        delete(&ws, "d").await?;
        ws.rename("bin", "d")?;
        add(&ws, "d").await?;
        assert_eq!(ws.pending().await?, ["d/e/f.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["d/e/f.txt -> d/e/f.txt"]);
        Ok(())
    }

    // What isn't there again stays deleted
    #[tokio::test]
    async fn a_deleted_folder_made_again_with_less_in_it() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, "a").await?;
        ws.write("a/c.txt", "c")?;
        ws.write("a/new.txt", "new")?;
        add(&ws, "a").await?;
        let expected = ["a/b.txt: Delete", "a/c.txt: Changed", "a/new.txt: Add"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["a/b.txt -> a/b.txt", "a/c.txt -> a/c.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_committed_folder_made_again_with_nothing_pending() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        add(&ws, "empty").await?;
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        add(&ws, "d").await?;
        assert_eq!(ws.pending().await?, ["d/e/f.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_file_replaced_by_a_folder_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, "g.txt").await?;
        ws.write("g.txt/x.txt", "x")?;
        add(&ws, "g.txt").await?;
        let expected = ["g.txt/: Changed", "g.txt/x.txt: Add"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["g.txt -> g.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_replaced_by_a_file_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, "d").await?;
        ws.write("d", "now a file")?;
        add(&ws, "d").await?;
        let expected = ["d: Changed", "d/e/: Delete", "d/e/f.txt: Delete"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["d -> d", "d/e -> d/e", "d/e/f.txt -> d/e/f.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[rustfmt::skip]
    #[rstest]
    #[case::a_file(&["x.log"], "x.log", &[])]
    #[case::a_folder(&["build/out.txt"], "build", &[])]
    #[case::in_an_ignored_folder(&["build/out.txt"], "build/out.txt", &[])]
    #[case::in_a_new_folder(&["new/x.log", "new/y.txt", "new/build/z.txt"], "new", &["new/: Add", "new/y.txt: Add"])]
    #[tokio::test]
    async fn what_is_ignored_and_untracked_is_not_added(#[case] files: &[&str], #[case] path: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree().file(".pvcsignore", "*.log\nbuild/\n")).await?;
        for file in files { ws.write(file, "x")?; }
        add(&ws, path).await?;
        assert_eq!(ws.pending().await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn what_is_ignored_and_tracked_is_still_changed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree().file("a/debug.log", "log")).await?;
        ws.write(".pvcsignore", "*.log\n")?;
        add(&ws, ".pvcsignore").await?;
        ws.write("a/debug.log", "new")?;
        add(&ws, "a/debug.log").await?;
        assert_eq!(ws.pending().await?, [".pvcsignore: Add", "a/debug.log: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn on_a_branch_with_no_commits() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        ws.write("a/b.txt", "b")?;
        add(&ws, "a").await?;
        assert_eq!(ws.pending().await?, ["a/: Add", "a/b.txt: Add"]);
        Ok(())
    }
}

mod change_file {
    use super::*;

    #[tokio::test]
    async fn a_committed_file_is_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("d/e/f.txt", "new")?;
        change(&ws, "d/e/f.txt").await?;
        assert_eq!(ws.pending().await?, ["d/e/f.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["d/e/f.txt -> d/e/f.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn what_is_already_pending_stays_so() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("g.txt", "changed")?;
        change(&ws, "g.txt").await?;
        not_to_be_committed(&ws, "g.txt").await?;
        ws.write("h.txt", "new")?;
        add(&ws, "h.txt").await?;
        renamed(&ws, "a/b.txt", "a/b2.txt").await?;
        ws.write("a/b2.txt", "new")?;
        add(&ws, "a/b2.txt").await?;
        let expected = ["a/b2.txt: RenamedAndChanged from a/b.txt", "g.txt: Changed (not to be committed)", "h.txt: Add"];
        assert_eq!(ws.pending().await?, expected);

        for path in ["g.txt", "h.txt", "a/b2.txt"] { change(&ws, path).await?; }
        assert_eq!(ws.pending().await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_is_renamed_and_changed() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "g2.txt").await?;
        not_to_be_committed(&ws, "g2.txt").await?;
        ws.write("g2.txt", "new")?;
        change(&ws, "g2.txt").await?;
        assert_eq!(ws.pending().await?, ["g2.txt: RenamedAndChanged from g.txt (not to be committed)"]);
        assert_eq!(named(&mut ws).await?, ["g2.txt -> g.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn in_a_renamed_folder() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "d", "d2").await?;
        ws.write("d2/e/f.txt", "new")?;
        change(&ws, "d2/e/f.txt").await?;
        assert_eq!(ws.pending().await?, ["d2/: Renamed from d/", "d2/e/f.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["d2 -> d", "d2/e/f.txt -> d/e/f.txt"]);
        Ok(())
    }

    // On Windows a folder is reported modified when something in it is
    #[tokio::test]
    async fn a_folder_still_a_folder_is_not_changed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/new.txt", "new")?;
        add(&ws, "a/new.txt").await?;
        change(&ws, "a").await?;
        change(&ws, "empty").await?;
        renamed(&ws, "d", "d2").await?;
        change(&ws, "d2").await?;
        assert_eq!(ws.pending().await?, ["a/new.txt: Add", "d2/: Renamed from d/"]);
        Ok(())
    }

    #[tokio::test]
    async fn what_is_not_committed_is_not_changed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree().file(".pvcsignore", "*.log\n")).await?;
        ws.write("x.log", "x")?;
        change(&ws, "x.log").await?;
        ws.write("h.txt", "x")?;
        change(&ws, "h.txt").await?;
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    #[tokio::test]
    async fn on_a_branch_with_no_commits() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        ws.write("a.txt", "a")?;
        change(&ws, "a.txt").await?;
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }
}

mod delete_file {
    use super::*;

    #[rustfmt::skip]
    #[rstest]
    #[case::a_file("g.txt", &["g.txt: Delete"])]
    #[case::a_file_in_a_folder("a/b.txt", &["a/b.txt: Delete"])]
    #[case::an_empty_folder("empty", &["empty/: Delete"])]
    #[case::a_folder_with_contents("d", &["d/: Delete", "d/e/: Delete", "d/e/f.txt: Delete"])]
    #[case::a_folder_inside_another("d/e", &["d/e/: Delete", "d/e/f.txt: Delete"])]
    #[tokio::test]
    async fn what_is_committed_is_deleted(#[case] path: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, path).await?;
        assert_eq!(ws.pending().await?, expected);
        let expected_named = expected.iter().map(|line| {
            let path = line.split(':').next().unwrap_or_default().trim_end_matches('/');
            format!("{path} -> {path}")
        }).collect::<Vec<_>>();
        assert_eq!(named(&mut ws).await?, expected_named);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn what_was_added_is_forgotten() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("h.txt", "new")?;
        add(&ws, "h.txt").await?;
        ws.write("new/sub/x.txt", "new")?;
        add(&ws, "new").await?;
        ws.write("new2.txt", "new")?;
        add(&ws, "new2.txt").await?;
        removed(&ws, "h.txt").await?;
        removed(&ws, "new").await?;
        assert_eq!(ws.pending().await?, ["new2.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_file_is_deleted() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("g.txt", "changed")?;
        change(&ws, "g.txt").await?;
        not_to_be_committed(&ws, "g.txt").await?;
        removed(&ws, "g.txt").await?;
        assert_eq!(ws.pending().await?, ["g.txt: Delete (not to be committed)"]);
        assert_eq!(named(&mut ws).await?, ["g.txt -> g.txt"]);
        Ok(())
    }

    // The watcher can be told twice
    #[tokio::test]
    async fn a_deleted_file_stays_deleted() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, "g.txt").await?;
        not_to_be_committed(&ws, "g.txt").await?;
        delete(&ws, "g.txt").await?;
        assert_eq!(ws.pending().await?, ["g.txt: Delete (not to be committed)"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_file_is_deleted_at_its_committed_path() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a/b.txt", "a/b2.txt").await?;
        renamed(&ws, "g.txt", "g2.txt").await?;
        ws.write("g2.txt", "changed")?;
        change(&ws, "g2.txt").await?;
        not_to_be_committed(&ws, "g2.txt").await?;
        removed(&ws, "a/b2.txt").await?;
        removed(&ws, "g2.txt").await?;
        assert_eq!(ws.pending().await?, ["a/b.txt: Delete", "g.txt: Delete (not to be committed)"]);
        assert_eq!(named(&mut ws).await?, ["a/b.txt -> a/b.txt", "g.txt -> g.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_folder_is_deleted_at_its_committed_path() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a", "a2").await?;
        renamed(&ws, "a2/b.txt", "a2/b2.txt").await?;
        ws.write("a2/c.txt", "changed")?;
        change(&ws, "a2/c.txt").await?;
        not_to_be_committed(&ws, "a2/c.txt").await?;
        ws.write("a2/new.txt", "new")?;
        add(&ws, "a2/new.txt").await?;
        removed(&ws, "a2").await?;
        let expected = ["a/: Delete", "a/b.txt: Delete", "a/c.txt: Delete (not to be committed)"];
        assert_eq!(ws.pending().await?, expected);
        assert_eq!(named(&mut ws).await?, ["a -> a", "a/b.txt -> a/b.txt", "a/c.txt -> a/c.txt"]);
        Ok(())
    }

    // Deleted where it is, under the folder's new name
    #[tokio::test]
    async fn in_a_renamed_folder() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "d", "d2").await?;
        removed(&ws, "d2/e").await?;
        assert_eq!(ws.pending().await?, ["d2/: Renamed from d/", "d2/e/: Delete", "d2/e/f.txt: Delete"]);
        assert_eq!(named(&mut ws).await?, ["d2 -> d", "d2/e -> d/e", "d2/e/f.txt -> d/e/f.txt"]);
        Ok(())
    }

    // As editors that save by renaming the file to a backup, writing it again, then deleting the backup do: the
    // committed file is changed
    #[tokio::test]
    async fn a_renamed_file_deleted_where_a_new_one_took_its_place() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "g.txt", "g.txt.bak").await?;
        ws.write("g.txt", "new")?;
        add(&ws, "g.txt").await?;
        removed(&ws, "g.txt.bak").await?;
        assert_eq!(ws.pending().await?, ["g.txt: Changed"]);
        assert_eq!(named(&mut ws).await?, ["g.txt -> g.txt"]);
        assert_eq!(as_refreshed(&mut ws).await?, ["g.txt: Changed"]);
        Ok(())
    }

    // Kept when the folder is deleted, as they are when it's committed
    #[tokio::test]
    async fn a_folder_s_contents_keep_whether_they_are_to_be_committed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/b.txt", "changed")?;
        change(&ws, "a/b.txt").await?;
        not_to_be_committed(&ws, "a/b.txt").await?;
        removed(&ws, "a").await?;
        assert_eq!(ws.pending().await?, ["a/: Delete", "a/b.txt: Delete (not to be committed)", "a/c.txt: Delete"]);
        Ok(())
    }

    #[tokio::test]
    async fn what_is_not_committed_or_pending_is_left_alone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree().file(".pvcsignore", "*.log\n")).await?;
        ws.write("x.log", "x")?;
        removed(&ws, "x.log").await?;
        delete(&ws, "never-there.txt").await?;
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    #[tokio::test]
    async fn on_a_branch_with_no_commits() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        ws.write("a/b.txt", "b")?;
        add(&ws, "a").await?;
        removed(&ws, "a/b.txt").await?;
        assert_eq!(ws.pending().await?, ["a/: Add"]);
        removed(&ws, "a").await?;
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }
}

/// A folder far deeper than anyone makes, added in one go on a tokio worker's stack. A function that recursed once per
/// folder through boxed futures overflowed that stack at a few hundred folders in debug builds; an overflow aborts the
/// test's process, which nextest reports as `SIGABRT`.
mod deep {
    use super::*;

    /// The longest path the system takes: Linux's `PATH_MAX`, and macOS's. Windows takes longer ones, as `std` passes
    /// long paths on with `\\?\`.
    const MAX_PATH: usize = if cfg!(target_os = "macos") { 1024 } else { 4096 };

    /// The size of a tokio worker thread's stack.
    const STACK_SIZE: usize = 2 * 1024 * 1024;

    fn on_worker_stack<T: Send + 'static>(future: impl Future<Output = Result<T, anyhow::Error>> + Send + 'static) -> Result<T, anyhow::Error> {
        let thread = std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(future))?;
        thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    #[test]
    fn adding_a_deep_folder() -> Result<(), anyhow::Error> {
        on_worker_stack(async {
            let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
            // Folders named `d` as deep as the deepest file's absolute path allows, up to 2,048. The limit is on the path
            // once its links are followed, which can be longer than `ws.dir`: macOS's temporary folder is under `/var`,
            // a link to `/private/var`.
            let dir_len = std::fs::canonicalize(&ws.dir)?.as_os_str().len();
            let depth = ((MAX_PATH - 1 - dir_len - "/f.txt".len()) / 2).min(2048);
            let folders = (1..=depth).map(|depth| vec!["d"; depth].join("/")).collect::<Vec<_>>();
            let deepest_file = format!("{}/f.txt", folders[depth - 1]);
            ws.write(&deepest_file, "f")?;

            add(&ws, "d").await?;
            let mut expected = folders.iter().map(|folder| format!("{folder}/: Add")).collect::<Vec<_>>();
            expected.push(format!("{deepest_file}: Add"));
            expected.sort();
            assert_eq!(ws.pending().await?, expected);
            assert!(depth > 400, "only {depth} folders deep");
            Ok(())
        })
    }
}
