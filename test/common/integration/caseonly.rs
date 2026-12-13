//! Names that differ only by case (`a.txt` and `A.txt`) where the file system ignores case, as it usually does on
//! Windows and macOS: they're one path on disk, though pending changes and commits keep them apart.
//!
//! Each test starts from [`TestWorkspace::with_tree_ignoring_case`], so it returns early on Linux unless the temporary
//! folder ignores case. To run them there, point `TMPDIR` at a folder with case folding on (`chattr +F`, on a file
//! system mounted with it, as `mount -t tmpfs -o casefold` is).
//!
//! What's recorded follows the names on disk, so a rename only by case is a delete and an add, as any rename
//! `refresh_pending` finds is, or a rename where `rename_file` is told of it. A commit holding both names checks out as
//! one file, which is then changed and the other deleted, as git has it. Switching between `move_working_parent`'s
//! commits is tested in its unit tests.

use common::{
    testing::{TestWorkspace, Tree},
    workspace::op::{
        addfile::add_file,
        changefile::change_file,
        pending::refresh_pending,
        renamefile::rename_file,
        undo::undo,
    },
};

fn tree() -> Tree {
    Tree::new()
        .file(".pvcsignore", "*.log\n")
        .file("a.txt", "a")
        .file("B.txt", "b")
        .file("Dir/x.txt", "x")
        .file("low/y.txt", "y")
        .file("other.txt", "o")
        // `é` as one code point, and `ï` as an `i` and a combining mark
        .file("caf\u{E9}.txt", "c")
        .file("nai\u{308}ve.txt", "n")
}

/// Renames on disk only by case: through another name, as Linux's case-folding folders take a rename to the same name
/// in another case as a rename to itself, which does nothing. Windows and macOS end the same either way.
fn rename_case(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    let other = format!("{from}.other");
    ws.rename(from, &other)?;
    ws.rename(&other, to)
}

/// Checks `undo` gives back the committed tree, with `ignored` (written by the test, and ignored) still on disk, and
/// that nothing is pending, then or once `refresh_pending` has looked again
async fn assert_undone(ws: &mut TestWorkspace, ignored: &[(&str, &str)]) -> Result<(), anyhow::Error> {
    undo(ws.dir.clone()).await?;
    let expected = ignored.iter().fold(tree(), |tree, (path, contents)| tree.file(path, *contents));
    assert_eq!(ws.disk_tree()?, expected);
    assert!(ws.pending().await?.is_empty());
    refresh_pending(&ws.dir).await?;
    assert!(ws.pending().await?.is_empty());
    Ok(())
}

mod a_rename_only_by_case {
    use super::*;

    // Undoing a delete before the add at the same path in another case wrote the committed file into the added one,
    // which was then moved aside with it, leaving neither: a file renamed to an upper case name, or a folder to a lower
    // case one
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::of_a_file_to_upper_case("a.txt", "A.txt", &["A.txt: Add", "a.txt: Delete"])]
    #[case::of_a_file_to_lower_case("B.txt", "b.txt", &["B.txt: Delete", "b.txt: Add"])]
    #[case::of_a_folder_to_lower_case("Dir", "dir", &["Dir/: Delete", "Dir/x.txt: Delete", "dir/: Add", "dir/x.txt: Add"])]
    #[case::of_a_folder_to_upper_case("low", "LOW", &["LOW/: Add", "LOW/y.txt: Add", "low/: Delete", "low/y.txt: Delete"])]
    #[tokio::test]
    async fn found_by_refresh_pending_is_a_delete_and_an_add(#[case] from: &str, #[case] to: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        rename_case(&ws, from, to)?;

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, expected);
        ws.check_disk().await?;

        assert_undone(&mut ws, &[]).await
    }

    // Undoing the rename moved it back to the name it already had on Linux's case-folding folders
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::of_a_file("a.txt", "A.txt", "A.txt: Renamed from a.txt")]
    #[case::of_a_folder("Dir", "dir", "dir/: Renamed from Dir/")]
    #[tokio::test]
    async fn told_to_rename_file_is_a_rename(#[case] from: &str, #[case] to: &str, #[case] expected: &str) -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        rename_case(&ws, from, to)?;

        rename_file(&ws.dir, &from.to_string(), to.to_string()).await?;
        assert_eq!(ws.pending().await?, [expected]);
        ws.check_disk().await?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, [expected]);

        assert_undone(&mut ws, &[]).await
    }

    // The folder stays for the ignored file in it, so writing the committed folder found it already there, under the
    // other name, which it kept: `refresh_pending` then found the rename again
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::to_lower_case("Dir", "dir")]
    #[case::to_upper_case("low", "LOW")]
    #[tokio::test]
    async fn of_a_folder_with_an_ignored_file_in_it_is_undone(#[case] from: &str, #[case] to: &str) -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        let ignored = format!("{from}/debug.log");
        ws.write(&ignored, "log")?;
        rename_case(&ws, from, to)?;
        refresh_pending(&ws.dir).await?;

        assert_undone(&mut ws, &[(&ignored, "log")]).await
    }
}

// Linux's case-folding folders and APFS also read a name written with a letter and a combining mark as the same name
// as one written with the letter that has the mark, as with case: NTFS doesn't, and there these are plain renames
mod a_rename_only_by_normalization {
    use super::*;

    // Ordering paths by case alone, undoing the delete of the composed name came before the add of the decomposed one,
    // so the committed file was written into the added one, which was then removed with it
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::to_decomposed("caf\u{E9}.txt", "cafe\u{301}.txt", &["cafe\u{301}.txt: Add", "caf\u{E9}.txt: Delete"])]
    #[case::to_composed("nai\u{308}ve.txt", "na\u{EF}ve.txt", &["nai\u{308}ve.txt: Delete", "na\u{EF}ve.txt: Add"])]
    #[tokio::test]
    async fn found_by_refresh_pending_is_a_delete_and_an_add(#[case] from: &str, #[case] to: &str, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        rename_case(&ws, from, to)?;

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, expected);
        ws.check_disk().await?;

        assert_undone(&mut ws, &[]).await
    }

    #[tokio::test]
    async fn written_after_the_committed_file_is_deleted_is_undone() -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        ws.remove("caf\u{E9}.txt")?;
        ws.write("cafe\u{301}.txt", "new")?;

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["cafe\u{301}.txt: Add", "caf\u{E9}.txt: Delete"]);
        ws.check_disk().await?;

        assert_undone(&mut ws, &[]).await
    }
}

mod written_in_another_case {
    use super::*;

    // As a rename only by case found by `refresh_pending`, with new contents
    #[tokio::test]
    async fn after_the_committed_file_is_deleted_is_a_delete_and_an_add() -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        ws.remove("a.txt")?;
        ws.write("A.txt", "new")?;

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["A.txt: Add", "a.txt: Delete"]);
        ws.check_disk().await?;

        assert_undone(&mut ws, &[]).await
    }

    // Undoing the delete wrote the deleted file into the renamed one, which was then moved back: the renamed file held
    // the deleted one's contents, and the deleted one wasn't there
    #[tokio::test]
    async fn by_a_rename_over_a_deleted_file_is_undone() -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        ws.remove("a.txt")?;
        refresh_pending(&ws.dir).await?;
        ws.rename("other.txt", "A.txt")?;

        rename_file(&ws.dir, &"other.txt".to_string(), "A.txt".to_string()).await?;
        assert_eq!(ws.pending().await?, ["A.txt: Renamed from other.txt", "a.txt: Delete"]);
        ws.check_disk().await?;

        assert_undone(&mut ws, &[]).await
    }
}

// Left as it is, as git has it: committing the change and the delete leaves one of them
mod both_names_committed {
    use super::*;

    fn tree() -> Tree {
        Tree::new().file("A.txt", "upper").file("a.txt", "lower")
    }

    #[tokio::test]
    async fn are_one_file_changed_and_the_other_deleted() -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        // Written in order, so the first name with the last contents
        assert_eq!(ws.disk_tree()?, Tree::new().file("A.txt", "lower"));

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["A.txt: Changed", "a.txt: Delete"]);
        ws.check_disk().await?;

        // Undone, each is written in turn, so the file has the last one's contents and the other is deleted again
        undo(ws.dir.clone()).await?;
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.disk_tree()?, Tree::new().file("A.txt", "upper"));
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Delete"]);
        Ok(())
    }
}

// The operations take the path they're given as the file's name. Left as it is: `refresh_pending`, which reads the
// names on disk, puts it right.
mod a_path_given_in_another_case {
    use super::*;

    #[tokio::test]
    async fn is_not_changed_and_is_added() -> Result<(), anyhow::Error> {
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        ws.write("A.TXT", "changed")?;
        assert_eq!(ws.disk_tree()?, tree().file("a.txt", "changed"));

        change_file(&ws.dir, &ws.path("A.TXT")).await?;
        assert!(ws.pending().await?.is_empty());
        add_file(&ws.dir, &ws.path("A.TXT"), "A.TXT".to_string()).await?;
        assert_eq!(ws.pending().await?, ["A.TXT: Add"]);

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
        ws.check_disk().await
    }
}
