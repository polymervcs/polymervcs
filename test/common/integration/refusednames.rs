//! Names no commit can have (`paths::component` refuses them, as Windows can't write them or some system reads them as
//! the workspace's `.pvcs` folder or a `.pvcsignore`), which Linux and macOS allow on disk: `a\b.txt`, `a?.txt`, `CON`,
//! `x.`, `.PVCSIGNORE`. Where an operation finds one, it's an error that names the file, unless an ignore rule covers
//! it, in which case it's left alone like any ignored file, as for a name that isn't valid UTF-8 (`nonutf8.rs`). So none
//! is ever pending. Names some system reads as `.pvcs` are always ignored, so they're never an error.

use std::path::Path;

use common::{
    paths::component,
    testing::{TestWorkspace, Tree},
    workspace::op::{
        addfile::add_file,
        pending::refresh_pending,
        refreshignored::{ignore_rules_folder, refresh_ignored},
        renamefile::rename_file,
        undo::undo,
    },
};
use rstest::rstest;

fn tree() -> Tree {
    Tree::new()
        .file(".pvcsignore", "*.tmp\nbuild/\n")
        .file("a/b.txt", "b")
        .file("top.txt", "t")
}

/// Checks `err` says `path`, whose last name is `name`, can't be committed, and why
#[track_caller]
fn assert_refused(err: anyhow::Error, path: &Path, name: &str) {
    let why = component(name).expect_err("a name component refuses");
    assert_eq!(err.to_string(), format!("{} can't be committed: {name:?} {why}", path.display()));
}

#[tokio::test]
async fn the_message_says_which_name_and_why() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("a/x?.txt", "x")?;
    let err = refresh_pending(&ws.dir).await.expect_err("refused");
    assert_eq!(
        err.to_string(),
        format!(
            "{} can't be committed: \"x?.txt\" can't be written on Windows, which refuses names ending in a dot or space, or with control characters or any of <>:\"|?*",
            ws.path("a/x?.txt").display(),
        ),
    );
    Ok(())
}

mod refresh_pending {
    use super::*;

    #[rstest]
    #[case::a_backslash("a\\b.txt")]
    #[case::a_colon("ab:c.txt")]
    #[case::a_drive("c:d.txt")]
    #[case::a_question_mark("a?.txt")]
    #[case::a_star("a*.txt")]
    #[case::angle_brackets("<a>")]
    #[case::a_bar("a|b")]
    #[case::a_quote("a\"b")]
    #[case::a_control_character("a\u{1}b")]
    #[case::a_trailing_dot("x.")]
    #[case::a_trailing_space("x ")]
    #[case::a_device("CON")]
    #[case::a_device_with_an_extension("aux.txt")]
    // In a folder with no `.pvcsignore`: where file systems ignore case, writing it beside one only rewrites that one
    #[case::pvcsignore_in_another_case("a/.PVCSIGNORE")]
    #[tokio::test]
    async fn a_name_no_commit_can_have_is_an_error(#[case] path: &str) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        ws.write(path, "x")?;

        let name = path.rsplit('/').next().unwrap();
        assert_refused(refresh_pending(&ws.dir).await.expect_err("refused"), &ws.path(path), name);
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[rstest]
    #[case::in_a_committed_folder("a")]
    #[case::in_a_new_folder("new/sub")]
    #[tokio::test]
    async fn one_in_a_folder_is_an_error(#[case] folder: &str) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        let path = format!("{folder}/a?.txt");
        ws.write(&path, "x")?;

        assert_refused(refresh_pending(&ws.dir).await.expect_err("refused"), &ws.path(&path), "a?.txt");
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_so_named_is_an_error() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("aux/x.txt", "x")?;

        assert_refused(refresh_pending(&ws.dir).await.expect_err("refused"), &ws.path("aux"), "aux");
        Ok(())
    }

    #[rstest]
    #[case::by_its_own_name("a/a?.tmp")]
    #[case::in_an_ignored_folder("build/sub/a?.txt")]
    #[case::an_ignored_folder_so_named("a/CON.tmp/x.txt")]
    // Never tracked, whatever the rules say
    #[case::a_name_read_as_pvcs("a/.PVCS/x.txt")]
    #[case::another_name_read_as_pvcs("a/.pvcs./x.txt")]
    #[tokio::test]
    async fn one_that_is_ignored_is_left_out(#[case] path: &str) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        ws.write(path, "x")?;

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["new.txt: Add"]);
        Ok(())
    }
}

mod refresh_ignored {
    use super::*;

    #[tokio::test]
    async fn one_a_rule_no_longer_ignores_is_an_error() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/a?.tmp", "x")?;
        ws.write(".pvcsignore", "build/\n")?;

        assert_refused(refresh_ignored(&ws.dir, "").await.expect_err("refused"), &ws.path("a/a?.tmp"), "a?.tmp");
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn one_still_ignored_is_left_out() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/a?.tmp", "x")?;
        ws.write("a/new.txt", "new")?;

        refresh_ignored(&ws.dir, "").await?;
        assert_eq!(ws.pending().await?, ["a/new.txt: Add"]);
        Ok(())
    }
}

mod add_file {
    use super::*;

    #[tokio::test]
    async fn the_file_itself_is_an_error() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/a?.txt", "x")?;

        assert_refused(add_file(&ws.dir, &ws.path("a/a?.txt"), "a/a?.txt".to_string()).await.expect_err("refused"), &ws.path("a/a?.txt"), "a?.txt");
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn the_file_itself_when_ignored_is_left_out() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a/a?.tmp", "x")?;

        add_file(&ws.dir, &ws.path("a/a?.tmp"), "a/a?.tmp".to_string()).await?;
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn one_in_a_new_folder_is_an_error() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/x.txt", "x")?;
        ws.write("new/a?.txt", "x")?;

        assert_refused(add_file(&ws.dir, &ws.path("new"), "new".to_string()).await.expect_err("refused"), &ws.path("new/a?.txt"), "a?.txt");
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn an_ignored_one_in_a_new_folder_is_left_out() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/x.txt", "x")?;
        ws.write("new/a?.tmp", "x")?;

        add_file(&ws.dir, &ws.path("new"), "new".to_string()).await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/x.txt: Add"]);
        Ok(())
    }
}

/// What's renamed away is deleted, and the new name is an error, as it can't be pending
#[tokio::test]
async fn renaming_a_file_to_such_a_name_deletes_it_and_is_an_error() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.rename("top.txt", "top?.txt")?;

    let err = rename_file(&ws.dir, &"top.txt".to_string(), "top?.txt".to_string()).await.expect_err("refused");
    assert_refused(err, &ws.path("top?.txt"), "top?.txt");
    assert_eq!(ws.pending().await?, ["top.txt: Delete"]);
    Ok(())
}

/// Deleting a folder keeps what's in it that the rules ignore, and such a name is kept too: it can't be pending, so
/// nothing says it would be lost, and a folder holding one is left with it in it.
#[tokio::test]
async fn undoing_an_added_folder_keeps_one() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("new/x.txt", "x")?;
    add_file(&ws.dir, &ws.path("new"), "new".to_string()).await?;
    ws.write("new/sub/a?.txt", "x")?;

    undo(ws.dir.clone()).await?;
    assert!(ws.path("new/sub/a?.txt").is_file());
    assert!(!ws.path("new/x.txt").exists());
    assert!(ws.pending().await?.is_empty());
    Ok(())
}

/// Only `/` separates names in a path in the workspace, so a file named `a\.pvcsignore` holds no rules, for `a` or
/// anywhere else
#[test]
fn a_pvcsignore_after_a_backslash_is_not_ignore_rules() {
    assert_eq!(ignore_rules_folder("a\\.pvcsignore"), None);
    assert_eq!(ignore_rules_folder("d/a\\.pvcsignore"), None);
}
