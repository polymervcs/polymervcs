//! `undo`, which puts back on disk what's committed for each pending change marked to be committed (and for the deleted
//! folders those are in, which they can't be restored without), and leaves the other pending changes as they are.
//! Files that are ignored are never pending, so it leaves them alone. Renames are also tested with `rename_file`, in
//! `renamefile.rs`.

use common::{
    testing::{TestWorkspace, Tree},
    workspace::op::{
        addfile::add_file,
        changefile::change_file,
        deletefile::delete_file,
        pending::{refresh_pending, update_pending_file_to_be_committed},
        refreshignored::refresh_ignored,
        renamefile::rename_file,
        undo::undo,
    },
};

fn tree() -> Tree {
    Tree::new()
        .file("a/e.txt", "e")
        .file("a/sub/s.txt", "s")
        .dir("a/empty")
        .file("d/x.txt", "x")
        .file("top.txt", "t")
}

/// Bytes that `fastcdc` finds chunk boundaries in, so a file of them is committed as several blobs
fn varied_bytes(len: u32) -> Vec<u8> {
    (0..len).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    add_file(&ws.dir, &ws.path(path), path.to_string()).await
}

async fn write_and_add(ws: &TestWorkspace, path: &str, contents: &str) -> Result<(), anyhow::Error> {
    ws.write(path, contents)?;
    add(ws, path).await
}

async fn changed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    ws.write(path, "changed")?;
    change_file(&ws.dir, &ws.path(path)).await
}

async fn deleted(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    ws.remove(path)?;
    delete_file(&ws.dir, &ws.path(path)).await
}

async fn renamed(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &from.to_string(), to.to_string()).await
}

async fn not_to_be_committed(ws: &TestWorkspace, paths: &[&str]) -> Result<(), anyhow::Error> {
    for path in paths {
        update_pending_file_to_be_committed(&ws.dir, false, path.to_string()).await?;
    }
    Ok(())
}

async fn undone(ws: &TestWorkspace) -> Result<(), anyhow::Error> {
    undo(ws.dir.clone()).await
}

/// Undoes everything pending, and checks the disk is back to `tree` with nothing pending
async fn undone_back_to(ws: &TestWorkspace, tree: &Tree) -> Result<(), anyhow::Error> {
    undone(ws).await?;
    assert_eq!(ws.disk_tree()?, *tree);
    assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
    Ok(())
}

#[tokio::test]
async fn nothing_pending_changes_nothing() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    undone_back_to(&ws, &tree()).await
}

#[tokio::test]
async fn a_workspace_with_no_commits() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::new().await?;
    write_and_add(&ws, "new/n.txt", "n").await?;
    add(&ws, "new").await?;
    assert_eq!(ws.pending().await?, ["new/: Add", "new/n.txt: Add"]);
    undone_back_to(&ws, &Tree::new()).await
}

/// Each kind of pending change, undone back to what's committed
mod each_kind {
    use super::*;

    #[tokio::test]
    async fn an_added_file() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        write_and_add(&ws, "new.txt", "n").await?;
        write_and_add(&ws, "a/sub/new.txt", "n").await?;
        assert_eq!(ws.pending().await?, ["a/sub/new.txt: Add", "new.txt: Add"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn an_added_folder_and_what_is_in_it() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/n.txt", "n")?;
        ws.write("new/deeper/m.txt", "m")?;
        ws.mkdir("new/empty")?;
        ws.mkdir("a/sub/new")?;
        add(&ws, "new").await?;
        add(&ws, "a/sub/new").await?;
        assert_eq!(ws.pending().await?, ["a/sub/new/: Add", "new/: Add", "new/deeper/: Add", "new/deeper/m.txt: Add", "new/empty/: Add", "new/n.txt: Add"]);
        undone_back_to(&ws, &tree()).await
    }

    // Undone even when the disk already lost it
    #[tokio::test]
    async fn an_added_file_already_gone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        write_and_add(&ws, "new.txt", "n").await?;
        ws.remove("new.txt")?;
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_changed_file() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "top.txt").await?;
        changed(&ws, "a/sub/s.txt").await?;
        assert_eq!(ws.pending().await?, ["a/sub/s.txt: Changed", "top.txt: Changed"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_changed_file_of_several_blobs() -> Result<(), anyhow::Error> {
        let tree = tree().file("big.bin", varied_bytes(5_000)).file("empty.txt", "");
        let ws = TestWorkspace::with_tree(&tree).await?;
        changed(&ws, "big.bin").await?;
        changed(&ws, "empty.txt").await?;
        undone_back_to(&ws, &tree).await
    }

    #[tokio::test]
    async fn a_deleted_file() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "top.txt").await?;
        deleted(&ws, "a/sub/s.txt").await?;
        assert_eq!(ws.pending().await?, ["a/sub/s.txt: Delete", "top.txt: Delete"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_deleted_folder_and_what_was_in_it() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "a").await?;
        assert_eq!(ws.pending().await?, ["a/: Delete", "a/e.txt: Delete", "a/empty/: Delete", "a/sub/: Delete", "a/sub/s.txt: Delete"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_deleted_empty_folder() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "a/empty").await?;
        undone_back_to(&ws, &tree()).await
    }

    // Only the folder's delete pending, as when it's the only one reported: what was in it comes back too
    #[tokio::test]
    async fn a_deleted_folder_with_only_its_own_delete_pending() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "a").await?;
        for path in ["a/e.txt", "a/empty", "a/sub", "a/sub/s.txt"] {
            common::workspace::manytomany::pendingfile::PendingFile::filter_by_path(path.to_string())
                .delete()
                .exec(&mut common::open_workspace_db(&ws.dir).await?).await?;
        }
        assert_eq!(ws.pending().await?, ["a/: Delete"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_renamed_file() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "top.txt", "top2.txt").await?;
        renamed(&ws, "a/sub/s.txt", "a/sub/s2.txt").await?;
        assert_eq!(ws.pending().await?, ["a/sub/s2.txt: Renamed from a/sub/s.txt", "top2.txt: Renamed from top.txt"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_renamed_and_changed_file() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "top.txt", "top2.txt").await?;
        changed(&ws, "top2.txt").await?;
        assert_eq!(ws.pending().await?, ["top2.txt: RenamedAndChanged from top.txt"]);
        undone_back_to(&ws, &tree()).await
    }

    // What's pending in it is undone first, at its new path, then the folder is moved back
    #[tokio::test]
    async fn a_renamed_folder_with_changes_in_it() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a", "b").await?;
        changed(&ws, "b/e.txt").await?;
        deleted(&ws, "b/sub/s.txt").await?;
        renamed(&ws, "b/empty", "b/empty2").await?;
        write_and_add(&ws, "b/new.txt", "n").await?;
        assert_eq!(ws.pending().await?, [
            "b/: Renamed from a/",
            "b/e.txt: Changed",
            "b/empty2/: Renamed from a/empty/",
            "b/new.txt: Add",
            "b/sub/s.txt: Delete",
        ]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_file_replaced_by_a_folder() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("top.txt")?;
        ws.write("top.txt/n.txt", "n")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["top.txt/: Changed", "top.txt/n.txt: Add"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_folder_replaced_by_a_file() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("a")?;
        ws.write("a", "now a file")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["a: Changed", "a/e.txt: Delete", "a/empty/: Delete", "a/sub/: Delete", "a/sub/s.txt: Delete"]);
        undone_back_to(&ws, &tree()).await
    }

    // Moved back first, then made a file again
    #[tokio::test]
    async fn a_file_replaced_by_a_folder_then_renamed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "top.txt").await?;
        ws.write("top.txt/n.txt", "n")?;
        add(&ws, "top.txt").await?;
        renamed(&ws, "top.txt", "top2.txt").await?;
        assert_eq!(ws.pending().await?, ["top2.txt/: RenamedAndChanged from top.txt/", "top2.txt/n.txt: Add"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn a_folder_replaced_by_a_file_then_renamed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "a").await?;
        write_and_add(&ws, "a", "now a file").await?;
        renamed(&ws, "a", "a2").await?;
        assert_eq!(ws.pending().await?, ["a2: RenamedAndChanged from a", "a2/e.txt: Delete", "a2/empty/: Delete", "a2/sub/: Delete", "a2/sub/s.txt: Delete"]);
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn every_kind_at_once() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/e.txt", "changed")?;
        ws.remove("a/sub")?;
        ws.write("new/n.txt", "n")?;
        ws.remove("top.txt")?;
        ws.write("top.txt/n.txt", "n")?;
        ws.remove("d")?;
        ws.write("d", "now a file")?;
        refresh_pending(&ws.dir).await?;
        renamed(&ws, "a/empty", "a/empty2").await?;
        assert_eq!(ws.pending().await?, [
            "a/e.txt: Changed",
            "a/empty2/: Renamed from a/empty/",
            "a/sub/: Delete",
            "a/sub/s.txt: Delete",
            "d: Changed",
            "d/x.txt: Delete",
            "new/: Add",
            "new/n.txt: Add",
            "top.txt/: Changed",
            "top.txt/n.txt: Add",
        ]);
        undone_back_to(&ws, &tree()).await
    }
}

/// Only what's marked to be committed is undone, and the rest stays as it was, on disk and pending
mod partly {
    use super::*;

    #[tokio::test]
    async fn the_changes_not_to_be_committed_are_kept() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "top.txt").await?;
        changed(&ws, "a/e.txt").await?;
        write_and_add(&ws, "new.txt", "n").await?;
        write_and_add(&ws, "kept.txt", "k").await?;
        deleted(&ws, "d/x.txt").await?;
        deleted(&ws, "a/empty").await?;
        renamed(&ws, "a/sub/s.txt", "a/sub/s2.txt").await?;
        not_to_be_committed(&ws, &["a/e.txt", "kept.txt", "a/sub/s2.txt", "a/empty"]).await?;

        undone(&ws).await?;
        let expected = tree()
            .without("a/sub/s.txt")
            .without("a/empty")
            .file("a/sub/s2.txt", "s")
            .file("a/e.txt", "changed")
            .file("kept.txt", "k");
        assert_eq!(ws.disk_tree()?, expected);
        assert_eq!(ws.pending().await?, [
            "a/e.txt: Changed (not to be committed)",
            "a/empty/: Delete (not to be committed)",
            "a/sub/s2.txt: Renamed from a/sub/s.txt (not to be committed)",
            "kept.txt: Add (not to be committed)",
        ]);

        // And undone later, once they're marked again
        for path in ["a/e.txt", "kept.txt", "a/sub/s2.txt", "a/empty"] {
            update_pending_file_to_be_committed(&ws.dir, true, path.to_string()).await?;
        }
        undone_back_to(&ws, &tree()).await
    }

    #[tokio::test]
    async fn nothing_to_be_committed_changes_nothing() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        changed(&ws, "top.txt").await?;
        deleted(&ws, "a").await?;
        let pending = ws.pending().await?;
        let paths = ws.pending_files().await?.into_iter().map(|pending_file| pending_file.path).collect::<Vec<_>>();
        not_to_be_committed(&ws, &paths.iter().map(String::as_str).collect::<Vec<_>>()).await?;
        let disk = ws.disk_tree()?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, disk);
        assert_eq!(ws.pending().await?, pending.iter().map(|line| format!("{line} (not to be committed)")).collect::<Vec<_>>());
        Ok(())
    }

    // The folder stays, with what's kept in it, and what's undone in it goes
    #[tokio::test]
    async fn an_added_folder_holding_something_kept() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/kept.txt", "k")?;
        ws.write("new/gone.txt", "g")?;
        ws.write("new/deeper/kept.txt", "k")?;
        ws.write("new/deeper/gone.txt", "g")?;
        ws.write("new/other/gone.txt", "g")?;
        add(&ws, "new").await?;
        not_to_be_committed(&ws, &["new/kept.txt", "new/deeper/kept.txt"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("new/kept.txt", "k").file("new/deeper/kept.txt", "k"));
        assert_eq!(ws.pending().await?, [
            "new/: Add",
            "new/deeper/: Add",
            "new/deeper/kept.txt: Add (not to be committed)",
            "new/kept.txt: Add (not to be committed)",
        ]);
        Ok(())
    }

    // An added folder that isn't kept goes with everything in it, though it isn't marked: a commit couldn't take
    // what's in it without it either
    #[tokio::test]
    async fn an_added_folder_not_to_be_committed_holding_something_undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/n.txt", "n")?;
        add(&ws, "new").await?;
        not_to_be_committed(&ws, &["new"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().dir("new"));
        assert_eq!(ws.pending().await?, ["new/: Add (not to be committed)"]);
        Ok(())
    }

    // What was deleted in it and is kept stays deleted, and the rest comes back
    #[tokio::test]
    async fn a_deleted_folder_holding_something_kept() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "a").await?;
        not_to_be_committed(&ws, &["a/sub", "a/sub/s.txt"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().without("a/sub"));
        assert_eq!(ws.pending().await?, ["a/sub/: Delete (not to be committed)", "a/sub/s.txt: Delete (not to be committed)"]);
        Ok(())
    }

    // The deleted folders a marked change is in are undone with it, though they aren't marked, as it can't be
    // put back without them
    #[tokio::test]
    async fn a_deleted_folder_not_to_be_committed_holding_something_undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        deleted(&ws, "a").await?;
        not_to_be_committed(&ws, &["a", "a/e.txt", "a/empty", "a/sub"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().without("a/e.txt").without("a/empty"));
        assert_eq!(ws.pending().await?, ["a/e.txt: Delete (not to be committed)", "a/empty/: Delete (not to be committed)"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_replaced_by_a_file_with_only_the_file_undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("a")?;
        ws.write("a", "now a file")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, &["a/e.txt", "a/sub", "a/sub/s.txt"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().without("a/e.txt").without("a/sub"));
        assert_eq!(ws.pending().await?, ["a/e.txt: Delete (not to be committed)", "a/sub/: Delete (not to be committed)", "a/sub/s.txt: Delete (not to be committed)"]);
        Ok(())
    }

    // What was in it can't be put back in the file, so the file is undone too, though it isn't marked
    #[tokio::test]
    async fn a_folder_replaced_by_a_file_with_only_what_was_in_it_undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("a")?;
        ws.write("a", "now a file")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, &["a", "a/e.txt"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().without("a/e.txt"));
        assert_eq!(ws.pending().await?, ["a/e.txt: Delete (not to be committed)"]);
        Ok(())
    }

    // The folder stays where it was renamed to, with what's kept in it, and what's undone in it is undone there
    #[tokio::test]
    async fn a_renamed_folder_holding_something_kept() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a", "b").await?;
        changed(&ws, "b/e.txt").await?;
        changed(&ws, "b/sub/s.txt").await?;
        write_and_add(&ws, "b/new.txt", "n").await?;
        not_to_be_committed(&ws, &["b/e.txt"]).await?;

        undone(&ws).await?;
        let expected = Tree::new()
            .file("b/e.txt", "changed")
            .file("b/sub/s.txt", "s")
            .dir("b/empty")
            .file("d/x.txt", "x")
            .file("top.txt", "t");
        assert_eq!(ws.disk_tree()?, expected);
        assert_eq!(ws.pending().await?, ["b/: Renamed from a/", "b/e.txt: Changed (not to be committed)"]);
        Ok(())
    }

    // Undoing only what's in a renamed folder leaves it renamed
    #[tokio::test]
    async fn a_renamed_folder_not_to_be_committed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a", "b").await?;
        changed(&ws, "b/e.txt").await?;
        not_to_be_committed(&ws, &["b"]).await?;

        undone(&ws).await?;
        let expected = Tree::new()
            .file("b/e.txt", "e")
            .file("b/sub/s.txt", "s")
            .dir("b/empty")
            .file("d/x.txt", "x")
            .file("top.txt", "t");
        assert_eq!(ws.disk_tree()?, expected);
        assert_eq!(ws.pending().await?, ["b/: Renamed from a/ (not to be committed)"]);
        Ok(())
    }
}

/// Ignored files are never pending, so undoing what's around them leaves them where they are
mod ignored_files {
    use super::*;

    fn tree() -> Tree {
        super::tree().file(".pvcsignore", "*.tmp\nbuild/\n")
    }

    #[tokio::test]
    async fn in_an_added_folder() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/n.txt", "n")?;
        ws.write("new/x.tmp", "ignored")?;
        ws.write("new/deeper/y.tmp", "ignored")?;
        ws.write("new/deeper/n.txt", "n")?;
        ws.write("new/build/out.bin", "ignored")?;
        ws.write("new/gone/n.txt", "n")?;
        add(&ws, "new").await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/deeper/: Add", "new/deeper/n.txt: Add", "new/gone/: Add", "new/gone/n.txt: Add", "new/n.txt: Add"]);

        undone(&ws).await?;
        let expected = tree()
            .file("new/x.tmp", "ignored")
            .file("new/deeper/y.tmp", "ignored")
            .file("new/build/out.bin", "ignored");
        assert_eq!(ws.disk_tree()?, expected);
        assert!(ws.pending().await?.is_empty());
        // The folders left holding only ignored files aren't ignored themselves, so they're new folders again to
        // anything that looks
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/deeper/: Add"]);
        Ok(())
    }

    // The rules of a .pvcsignore that's undone with the folder still decide what in it stays
    #[tokio::test]
    async fn in_an_added_folder_by_its_own_rules() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/.pvcsignore", "*.log\n")?;
        ws.write("new/x.log", "ignored")?;
        ws.write("new/n.txt", "n")?;
        add(&ws, "new").await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/.pvcsignore: Add", "new/n.txt: Add"]);

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("new/x.log", "ignored"));
        Ok(())
    }

    #[tokio::test]
    async fn beside_undone_changes() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/x.tmp", "ignored")?;
        ws.write("build/out.bin", "ignored")?;
        changed(&ws, "a/e.txt").await?;
        deleted(&ws, "a/sub").await?;
        write_and_add(&ws, "a/new.txt", "n").await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("a/x.tmp", "ignored").file("build/out.bin", "ignored"));
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    // They move back with the folder
    #[tokio::test]
    async fn in_a_renamed_folder() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/x.tmp", "ignored")?;
        renamed(&ws, "a", "b").await?;
        undone_back_to(&ws, &tree().file("a/x.tmp", "ignored")).await
    }

    // An added file whose name is ignored was added before the rule was, so it isn't ignored but undone
    #[tokio::test]
    async fn an_added_file_whose_name_is_ignored() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&super::tree()).await?;
        write_and_add(&ws, "x.tmp", "added").await?;
        ws.write(".pvcsignore", "*.tmp\n")?;
        add(&ws, ".pvcsignore").await?;
        assert_eq!(ws.pending().await?, [".pvcsignore: Add", "x.tmp: Add"]);
        undone_back_to(&ws, &super::tree()).await
    }
}

/// A `.pvcsignore` whose change is undone takes back its rules: the pending changes follow the rules it has again
mod ignore_rules {
    use super::*;

    fn tree() -> Tree {
        super::tree().file("a/.pvcsignore", "*.tmp\n")
    }

    /// Writes a `.pvcsignore` and refreshes the ignored files under it, as the GUI's watcher does
    async fn rules_written(ws: &TestWorkspace, folder: &str, rules: &str) -> Result<(), anyhow::Error> {
        let path = match folder {
            "" => ".pvcsignore".to_string(),
            _ => format!("{folder}/.pvcsignore"),
        };
        let committed = ws.path(&path).exists();
        ws.write(&path, rules)?;
        match committed {
            true => change_file(&ws.dir, &ws.path(&path)).await?,
            false => add(ws, &path).await?,
        }
        refresh_ignored(&ws.dir, folder).await
    }

    #[tokio::test]
    async fn an_added_one() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        write_and_add(&ws, "d/new.log", "n").await?;
        rules_written(&ws, "d", "*.log\n").await?;
        assert_eq!(ws.pending().await?, ["d/.pvcsignore: Add"]);

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("d/new.log", "n"));
        assert_eq!(ws.pending().await?, ["d/new.log: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_one_ignoring_more() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        write_and_add(&ws, "a/new.log", "n").await?;
        rules_written(&ws, "a", "*.tmp\n*.log\n").await?;
        assert_eq!(ws.pending().await?, ["a/.pvcsignore: Changed"]);

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("a/new.log", "n"));
        assert_eq!(ws.pending().await?, ["a/new.log: Add"]);
        Ok(())
    }

    // What the edited rules stopped ignoring was added, but it was there, ignored, before: undoing the rules leaves it
    // there, ignored again
    #[tokio::test]
    async fn a_changed_one_ignoring_less() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/x.tmp", "ignored")?;
        rules_written(&ws, "a", "").await?;
        assert_eq!(ws.pending().await?, ["a/.pvcsignore: Changed", "a/x.tmp: Add"]);

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("a/x.tmp", "ignored"));
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_one_ignoring_less_with_only_the_rules_undone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/x.tmp", "ignored")?;
        rules_written(&ws, "a", "").await?;
        not_to_be_committed(&ws, &["a/x.tmp"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("a/x.tmp", "ignored"));
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_one() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/x.tmp", "ignored")?;
        deleted(&ws, "a/.pvcsignore").await?;
        refresh_ignored(&ws.dir, "a").await?;
        assert_eq!(ws.pending().await?, ["a/.pvcsignore: Delete", "a/x.tmp: Add"]);

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("a/x.tmp", "ignored"));
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_one() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/x.tmp", "ignored")?;
        renamed(&ws, "a/.pvcsignore", "a/.pvcsignore.old").await?;
        refresh_ignored(&ws.dir, "a").await?;
        assert_eq!(ws.pending().await?, ["a/.pvcsignore.old: Renamed from a/.pvcsignore", "a/x.tmp: Add"]);
        not_to_be_committed(&ws, &["a/x.tmp"]).await?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("a/x.tmp", "ignored"));
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_changed_one_ignoring_a_folder_no_more() -> Result<(), anyhow::Error> {
        let tree = super::tree().file(".pvcsignore", "build/\n");
        let ws = TestWorkspace::with_tree(&tree).await?;
        ws.write("build/out.bin", "ignored")?;
        ws.write("build/deeper/out.bin", "ignored")?;
        rules_written(&ws, "", "").await?;
        assert_eq!(ws.pending().await?, [".pvcsignore: Changed", "build/: Add", "build/deeper/: Add", "build/deeper/out.bin: Add", "build/out.bin: Add"]);

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree.file("build/out.bin", "ignored").file("build/deeper/out.bin", "ignored"));
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    // What the edited rules stopped ignoring, and was then changed or deleted, isn't put back: only what was there
    // before the undo is
    #[tokio::test]
    async fn what_was_ignored_and_is_gone() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/x.tmp", "ignored")?;
        ws.write("a/y.tmp", "ignored")?;
        rules_written(&ws, "a", "").await?;
        ws.remove("a/x.tmp")?;
        ws.write("a/y.tmp", "edited")?;

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("a/y.tmp", "edited"));
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }

    // Where a file is put back over the folder it was in, it can't go back
    #[tokio::test]
    async fn what_was_ignored_in_a_folder_that_is_a_file_again() -> Result<(), anyhow::Error> {
        let tree = super::tree().file(".pvcsignore", "*.tmp\n");
        let ws = TestWorkspace::with_tree(&tree).await?;
        ws.remove("top.txt")?;
        ws.write("top.txt/x.tmp", "ignored")?;
        ws.write(".pvcsignore", "")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, [".pvcsignore: Changed", "top.txt/: Changed", "top.txt/x.tmp: Add"]);

        undone_back_to(&ws, &tree).await
    }

    // The rules for the folder's old name apply again once it's renamed back, so what they ignore stays
    #[tokio::test]
    async fn a_folder_renamed_out_of_its_rules() -> Result<(), anyhow::Error> {
        let tree = super::tree().file(".pvcsignore", "keep/*.tmp\n").file("keep/k.txt", "k");
        let ws = TestWorkspace::with_tree(&tree).await?;
        ws.write("keep/x.tmp", "ignored")?;
        renamed(&ws, "keep", "kept").await?;
        assert_eq!(ws.pending().await?, ["kept/: Renamed from keep/", "kept/x.tmp: Add"]);

        undone(&ws).await?;
        assert_eq!(ws.disk_tree()?, tree.file("keep/x.tmp", "ignored"));
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        Ok(())
    }
}
