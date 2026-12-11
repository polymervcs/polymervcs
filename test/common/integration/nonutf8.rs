//! File names that aren't valid UTF-8, which Linux allows (any bytes but `/` and nul) and Windows allows too (any UTF-16
//! code units, unpaired surrogates included), but no pending change or commit can name, since their paths are text.
//! Where an operation lists a folder and finds one, it's an error that names the file, unless an ignore rule covers it,
//! in which case it's left alone like any ignored file: never recorded under some other name (a lossy one, with `�`),
//! and never deleted. `add_file`, `change_file` and `delete_file` given such a path are tested in `workspacepaths.rs`.

use std::{ffi::OsString, path::{Path, PathBuf}};

use common::{
    testing::{TestWorkspace, Tree},
    workspace::op::{
        addfile::add_file,
        pending::refresh_pending,
        refreshignored::refresh_ignored,
        undo::undo,
    },
};

/// `stem`, a byte (Linux) or code unit (Windows) that isn't valid UTF-8, then `extension`
fn bad_name(stem: &str, extension: &str) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec([stem.as_bytes(), b"\xff", extension.as_bytes()].concat())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let wide = stem.encode_utf16().chain([0xD800]).chain(extension.encode_utf16()).collect::<Vec<_>>();
        OsString::from_wide(&wide)
    }
}

/// Writes a file named `bad_name(stem, extension)` in `folder` ("" for the top), making the folder if needed, and gives
/// back its path
fn write_bad(ws: &TestWorkspace, folder: &str, stem: &str, extension: &str) -> Result<PathBuf, anyhow::Error> {
    let folder = ws.path(folder);
    std::fs::create_dir_all(&folder)?;
    let path = folder.join(bad_name(stem, extension));
    std::fs::write(&path, "x")?;
    Ok(path)
}

/// Checks `err` says `path` isn't valid UTF-8. Paths are compared by their parts, as on Windows the error's may have `\`
/// where `path` has `/`.
#[track_caller]
fn assert_not_utf8(err: anyhow::Error, path: &Path) {
    let message = err.to_string();
    let shown = message.strip_suffix(" isn't valid UTF-8").unwrap_or_else(|| panic!("not about UTF-8: {message}"));
    assert_eq!(Path::new(shown), Path::new(&path.display().to_string()));
}

fn tree() -> Tree {
    Tree::new()
        .file(".pvcsignore", "*.tmp\nbuild/\n")
        .file("a/b.txt", "b")
}

mod refresh_pending {
    use super::*;

    #[rstest::rstest]
    #[case::at_the_top("")]
    #[case::in_a_committed_folder("a")]
    #[case::in_a_new_folder("new/sub")]
    #[tokio::test]
    async fn a_name_that_is_not_utf8_is_an_error(#[case] folder: &str) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        let path = write_bad(&ws, folder, "bad", ".txt")?;

        assert_not_utf8(refresh_pending(&ws.dir).await.expect_err("not UTF-8"), &path);
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[rstest::rstest]
    #[case::by_its_own_name("a", "bad", ".tmp")]
    #[case::in_an_ignored_folder("build/sub", "bad", ".txt")]
    #[tokio::test]
    async fn one_that_is_ignored_is_left_out(#[case] folder: &str, #[case] stem: &str, #[case] extension: &str) -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        write_bad(&ws, folder, stem, extension)?;

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["new.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_ignored_folder_named_so_is_left_out_with_what_is_in_it() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        let folder = ws.path("a").join(bad_name("cache", ".tmp"));
        std::fs::create_dir(&folder)?;
        std::fs::write(folder.join("x.txt"), "x")?;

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
        let path = write_bad(&ws, "a", "bad", ".tmp")?;
        ws.write(".pvcsignore", "build/\n")?;

        assert_not_utf8(refresh_ignored(&ws.dir, "").await.expect_err("not UTF-8"), &path);
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn one_still_ignored_is_left_out() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        write_bad(&ws, "a", "bad", ".tmp")?;
        ws.write("a/new.txt", "new")?;

        refresh_ignored(&ws.dir, "").await?;
        assert_eq!(ws.pending().await?, ["a/new.txt: Add"]);
        Ok(())
    }
}

mod add_file {
    use super::*;

    /// The GUI's watcher names the path with `to_slash_lossy`, so the name it passes isn't the file's
    #[tokio::test]
    async fn the_file_itself_given_a_lossy_name_is_an_error() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        let path = write_bad(&ws, "a", "bad", ".txt")?;

        assert_not_utf8(add_file(&ws.dir, &path, "a/bad\u{FFFD}.txt".to_string()).await.expect_err("not UTF-8"), &path);
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn the_file_itself_when_ignored_is_left_out() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        let path = write_bad(&ws, "a", "bad", ".tmp")?;

        add_file(&ws.dir, &path, "a/bad\u{FFFD}.tmp".to_string()).await?;
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn an_ignored_one_in_a_new_folder_is_left_out() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/x.txt", "x")?;
        write_bad(&ws, "new", "bad", ".tmp")?;

        add_file(&ws.dir, &ws.path("new"), "new".to_string()).await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/x.txt: Add"]);
        Ok(())
    }
}

/// Deleting a folder keeps what's in it that the rules ignore, and a name that isn't UTF-8 is kept too: it can't be
/// pending, so nothing says it would be lost, and a folder holding one is left with it in it.
mod deleting_a_folder {
    use super::*;

    #[tokio::test]
    async fn undoing_an_added_folder_keeps_one() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/x.txt", "x")?;
        add_file(&ws.dir, &ws.path("new"), "new".to_string()).await?;
        let path = write_bad(&ws, "new/sub", "bad", ".txt")?;

        undo(ws.dir.clone()).await?;
        assert!(path.is_file());
        assert!(!ws.path("new/x.txt").exists());
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }
}
