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
