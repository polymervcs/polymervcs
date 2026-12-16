//! Where a workspace's and a server's files are (`paths`), and turning a path on disk back into a path in the
//! workspace. Paths are kept with `/` between names on every system, as `current_dir` gives the workspace folder, so
//! they compare equal however they were built.

use std::path::{Path, PathBuf};

use common::{
    paths::{
        blobs_dir, current_dir, db_dir, db_path, full_path, plain_windows_path, root_dir, workspace_absolute_path,
        workspace_db_path, workspace_exists, workspace_relative_path, workspace_repo_path,
    },
    testing::{TestWorkspace, Tree, rp},
    workspace::op::{addfile::add_file, changefile::change_file, deletefile::delete_file},
};
use rstest::rstest;

/// The text of a built path, to compare with what's expected.
fn text(path: PathBuf) -> String {
    path.into_os_string().into_string().expect("UTF-8")
}

#[cfg(unix)]
const WS: &str = "/home/u/ws";
#[cfg(windows)]
const WS: &str = "C:/Users/u/ws";

#[test]
fn a_workspaces_own_files_are_in_its_pvcs_folder() {
    let ws = Path::new(WS);
    assert_eq!(text(root_dir(ws)), format!("{WS}/.pvcs"));
    assert_eq!(text(db_dir(ws)), format!("{WS}/.pvcs/db"));
    assert_eq!(text(db_path(ws)), format!("{WS}/.pvcs/db/pvcs.db"));
    assert_eq!(text(workspace_db_path(ws)), format!("{WS}/.pvcs/workspace.db"));
    assert_eq!(text(blobs_dir(ws)), format!("{WS}/.pvcs/blobs"));
}

#[rstest]
#[case::a_file("a.txt", "/a.txt")]
#[case::nested("a/b/c.txt", "/a/b/c.txt")]
// The root, which `refresh_ignored` passes for the whole workspace, is the workspace folder itself
#[case::the_root("", "")]
fn a_path_in_the_workspace_is_under_its_folder(#[case] path: &str, #[case] expected: &str) {
    let ws = Path::new(WS);
    assert_eq!(text(full_path(ws, &rp(path))), format!("{WS}{expected}"));
    assert_eq!(text(workspace_absolute_path(ws, &rp(path))), format!("{WS}{expected}"));
}

/// Windows takes `\` between names too, and what's built from a folder given either way is the same.
#[cfg(windows)]
#[test]
fn backslashes_become_slashes() {
    let ws = Path::new("C:\\Users\\u\\ws");
    assert_eq!(text(root_dir(ws)), "C:/Users/u/ws/.pvcs");
    assert_eq!(text(db_dir(ws)), "C:/Users/u/ws/.pvcs/db");
    assert_eq!(text(db_path(ws)), "C:/Users/u/ws/.pvcs/db/pvcs.db");
    assert_eq!(text(workspace_db_path(ws)), "C:/Users/u/ws/.pvcs/workspace.db");
    assert_eq!(text(blobs_dir(ws)), "C:/Users/u/ws/.pvcs/blobs");
    assert_eq!(text(full_path(ws, &rp("a/b.txt"))), "C:/Users/u/ws/a/b.txt");
    assert_eq!(text(workspace_absolute_path(ws, &rp("a/b.txt"))), "C:/Users/u/ws/a/b.txt");
}

/// Elsewhere `\` is part of a name, and stays.
#[cfg(unix)]
#[test]
fn a_backslash_stays_in_a_name() {
    let ws = Path::new("/home/u/a\\b");
    assert_eq!(text(root_dir(ws)), "/home/u/a\\b/.pvcs");
    assert_eq!(text(full_path(ws, &rp("c\\d.txt"))), "/home/u/a\\b/c\\d.txt");
}

#[cfg(feature = "server")]
mod server {
    use std::path::Path;

    use common::paths::{server_auth_db_path, server_auth_dir, server_auth_secret_path, server_blobs_dir, server_db_dir, server_db_path, server_dir};

    use super::text;

    #[test]
    fn a_servers_files_are_in_its_folder() {
        let dir = Path::new("/srv/pvcs");
        assert_eq!(text(server_db_dir(dir)), "/srv/pvcs/db");
        assert_eq!(text(server_db_path(dir)), "/srv/pvcs/db/pvcs.db");
        assert_eq!(text(server_blobs_dir(dir)), "/srv/pvcs/blobs");
        assert_eq!(text(server_auth_dir(dir)), "/srv/pvcs/auth");
        assert_eq!(text(server_auth_db_path(dir)), "/srv/pvcs/auth/auth.db");
        assert_eq!(text(server_auth_secret_path(dir)), "/srv/pvcs/auth/auth.secret");
    }

    /// Only works out the path: nothing is read or made there.
    #[test]
    fn the_servers_folder_is_in_the_home_folder() {
        let home = dirs::home_dir().expect("a home folder");
        assert_eq!(server_dir(), home.join(".pvcs-server"));
        assert!(!text(server_dir()).contains('\\'));
    }
}

mod exists {
    use super::*;

    #[tokio::test]
    async fn a_workspace_exists() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        assert!(workspace_exists(&ws.dir));
        Ok(())
    }

    #[test]
    fn a_folder_with_only_the_workspace_database_counts() -> Result<(), anyhow::Error> {
        let dir = tempfile::tempdir()?;
        std::fs::create_dir(dir.path().join(".pvcs"))?;
        std::fs::write(dir.path().join(".pvcs/workspace.db"), "")?;
        assert!(workspace_exists(dir.path()));
        Ok(())
    }

    #[test]
    fn a_folder_without_a_workspace_database_doesnt() -> Result<(), anyhow::Error> {
        let dir = tempfile::tempdir()?;
        assert!(!workspace_exists(dir.path()), "an empty folder");
        std::fs::create_dir_all(dir.path().join(".pvcs/db"))?;
        std::fs::write(dir.path().join(".pvcs/db/pvcs.db"), "")?;
        assert!(!workspace_exists(dir.path()), "only the repository database");
        Ok(())
    }

    #[test]
    fn a_missing_folder_doesnt() -> Result<(), anyhow::Error> {
        let dir = tempfile::tempdir()?;
        assert!(!workspace_exists(&dir.path().join("missing")));
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_workspace_doesnt() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::new().await?;
        let dir = ws.dir.clone();
        drop(ws);
        assert!(!workspace_exists(&dir));
        Ok(())
    }
}

/// `workspace_relative_path` turns a path on disk, from the GUI's file watcher or from listing a folder, back into one
/// in the workspace. A path that isn't in it used to panic; a file watcher can report one, as macOS reports paths with
/// symbolic links resolved, so a workspace opened through a link gets paths under another folder.
mod relative {
    use super::*;

    fn relative(file_path: &str) -> Result<String, anyhow::Error> {
        Ok(text(workspace_relative_path(&PathBuf::from(WS), Path::new(file_path))?))
    }

    #[rstest]
    #[case::a_file("/a.txt", "a.txt")]
    #[case::nested("/a/b/c.txt", "a/b/c.txt")]
    #[case::the_workspace_folder("", "")]
    #[case::trailing_slash("/a/", "a")]
    #[case::pvcs_folder("/.pvcs/workspace.db", ".pvcs/workspace.db")]
    fn a_path_in_the_workspace_is_made_relative(#[case] under: &str, #[case] expected: &str) -> Result<(), anyhow::Error> {
        assert_eq!(relative(&format!("{WS}{under}"))?, expected);
        Ok(())
    }

    #[rstest]
    #[case::elsewhere("/srv/other/a.txt")]
    #[case::the_folder_above("/home/u")]
    #[case::a_folder_starting_with_its_name("/home/u/ws2/a.txt")]
    #[case::relative("a.txt")]
    #[case::out_with_dot_dot("/home/u/ws/../other/a.txt")]
    #[case::out_with_dot_dot_deeper("/home/u/ws/a/../../other/a.txt")]
    #[case::dot_dot_even_coming_back_in("/home/u/ws/a/../b.txt")]
    #[cfg_attr(unix, case::resolved_link("/private/home/u/ws/a.txt"))]
    fn a_path_outside_the_workspace_is_an_error(#[case] file_path: &str) {
        let file_path = file_path.replacen("/home/u/ws", WS, 1);
        let err = relative(&file_path).expect_err("outside");
        assert_eq!(err.to_string(), format!("{} isn't in the workspace {WS}", Path::new(&file_path).display()));
    }

    /// What the watcher calls with each path it's told about returns the error rather than panicking.
    #[tokio::test]
    async fn changing_or_deleting_a_file_outside_the_workspace_is_an_error() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
        let outside = tempfile::tempdir()?;
        let file = outside.path().join("a.txt");
        std::fs::write(&file, "changed")?;

        let expected = format!("{} isn't in the workspace {}", file.display(), ws.dir.display());
        assert_eq!(change_file(&ws.dir, &file).await.expect_err("outside").to_string(), expected);
        assert_eq!(delete_file(&ws.dir, &file).await.expect_err("outside").to_string(), expected);
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }
}

/// `workspace_repo_path`, and the operations the watcher calls with paths as the system gives them. On
/// Windows those have `\` between names (a folder's listing joins with it, and so does the watcher), which pending
/// files and commits never have: the server refuses a `\` in a commit.
mod slash {
    use super::*;

    #[test]
    fn a_path_joined_natively_has_slashes() -> Result<(), anyhow::Error> {
        let file_path = Path::new(WS).join("a").join("b").join("c.txt");
        assert_eq!(workspace_repo_path(&PathBuf::from(WS), &file_path)?, "a/b/c.txt");
        Ok(())
    }

    #[cfg(windows)]
    #[rstest]
    #[case::all_backslashes(r"C:\Users\u\ws\a\b\c.txt")]
    // The watcher joins what it's told onto the folder it watches, which has `/`
    #[case::backslashes_after_the_workspace_folder(r"C:/Users/u/ws\a\b\c.txt")]
    #[case::mixed(r"C:\Users/u\ws/a\b/c.txt")]
    fn backslashes_become_slashes_on_windows(#[case] file_path: &str) -> Result<(), anyhow::Error> {
        assert_eq!(workspace_repo_path(&PathBuf::from(WS), Path::new(file_path))?, "a/b/c.txt");
        Ok(())
    }

    #[test]
    fn a_path_outside_the_workspace_is_still_an_error() {
        let file_path = Path::new("/srv/other").join("a.txt");
        assert!(workspace_repo_path(&PathBuf::from(WS), &file_path).is_err());
    }

    /// Adding a folder adds what's in it under paths made from its listing
    #[tokio::test]
    async fn adding_a_folder_adds_its_contents_with_slashes() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
        ws.write("d/sub/x.txt", "x")?;
        ws.write("d/y.txt", "y")?;
        add_file(&ws.dir, &ws.dir.join("d"), rp("d")).await?;
        assert_eq!(ws.pending().await?, ["d/: Add", "d/sub/: Add", "d/sub/x.txt: Add", "d/y.txt: Add"]);
        Ok(())
    }

    #[tokio::test]
    async fn changing_or_deleting_a_file_in_a_folder_is_recorded_with_slashes() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&Tree::new().file("a/b/c.txt", "c").file("a/d.txt", "d")).await?;
        ws.write("a/b/c.txt", "changed")?;
        change_file(&ws.dir, &ws.dir.join("a").join("b").join("c.txt")).await?;
        ws.remove("a/d.txt")?;
        delete_file(&ws.dir, &ws.dir.join("a").join("d.txt")).await?;
        assert_eq!(ws.pending().await?, ["a/b/c.txt: Changed", "a/d.txt: Delete"]);
        Ok(())
    }

    /// These used to panic on a name that isn't valid UTF-8 (which Linux allows), in the watcher's thread
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_name_that_is_not_utf8_is_an_error() -> Result<(), anyhow::Error> {
        use std::os::unix::ffi::OsStrExt;

        let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
        let name = std::ffi::OsStr::from_bytes(b"bad\xff.txt");
        std::fs::create_dir(ws.dir.join("d"))?;
        let file_path = ws.dir.join("d").join(name);
        std::fs::write(&file_path, "x")?;

        let expected = format!("{} isn't valid UTF-8", file_path.display());
        assert_eq!(workspace_repo_path(&ws.dir, &file_path).expect_err("not UTF-8").to_string(), expected);
        assert_eq!(change_file(&ws.dir, &file_path).await.expect_err("not UTF-8").to_string(), expected);
        assert_eq!(delete_file(&ws.dir, &file_path).await.expect_err("not UTF-8").to_string(), expected);
        assert_eq!(add_file(&ws.dir, &ws.dir.join("d"), rp("d")).await.expect_err("not UTF-8").to_string(), expected);
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }
}

/// `plain_windows_path`, which the local config's path goes through on Windows. It only reads text, so it's checked on
/// every system.
mod plain_windows {
    use super::*;

    #[rstest]
    #[case::a_drive(r"\\?\C:\", r"C:\")]
    #[case::a_file(r"\\?\C:\Users\me\.pvcs\config.json", r"C:\Users\me\.pvcs\config.json")]
    #[case::a_lower_case_drive(r"\\?\d:\a", r"d:\a")]
    #[case::spaces_and_dots_inside(r"\\?\C:\My Files\a. b\c.d", r"C:\My Files\a. b\c.d")]
    #[case::unicode(r"\\?\C:\Пользователи\😁", r"C:\Пользователи\😁")]
    #[case::a_name_like_a_device(r"\\?\C:\console\com0\conin", r"C:\console\com0\conin")]
    fn is_the_path_without_its_prefix(#[case] verbatim: &str, #[case] plain: &str) {
        assert_eq!(plain_windows_path(verbatim), Some(plain));
    }

    #[rstest]
    #[case::not_verbatim(r"C:\a")]
    #[case::not_a_path_on_linux("/home/me/.pvcs/config.json")]
    #[case::a_network_path(r"\\?\UNC\server\share\a")]
    #[case::a_device_path(r"\\.\C:\a")]
    #[case::a_volume(r"\\?\Volume{0b1a3d6e-0000-0000-0000-100000000000}\a")]
    #[case::no_root(r"\\?\C:")]
    #[case::a_drive_that_is_not_a_letter(r"\\?\1:\a")]
    #[case::an_empty_name(r"\\?\C:\a\\b")]
    #[case::a_trailing_separator(r"\\?\C:\a\")]
    #[case::dot(r"\\?\C:\a\.\b")]
    #[case::dot_dot(r"\\?\C:\a\..\b")]
    #[case::a_trailing_dot(r"\\?\C:\a.\b")]
    #[case::a_trailing_space(r"\\?\C:\a\b ")]
    #[case::a_device(r"\\?\C:\a\CON")]
    #[case::a_device_with_an_extension(r"\\?\C:\a\nul.txt")]
    #[case::a_device_with_spaces(r"\\?\C:\lpt1 .txt")]
    #[case::an_illegal_character(r"\\?\C:\a?b")]
    #[case::a_stream(r"\\?\C:\a:stream")]
    #[case::a_forward_slash(r"\\?\C:\a/b")]
    #[case::a_control_character("\\\\?\\C:\\a\u{1}")]
    fn keeps_a_path_that_reads_differently_without_it(#[case] verbatim: &str) {
        assert_eq!(plain_windows_path(verbatim), None);
    }

    /// Windows counts UTF-16 code units, closing nul included, so a 260th one keeps the prefix
    #[test]
    fn a_path_as_long_as_max_path_keeps_its_prefix() {
        let longest = format!(r"\\?\C:\{}\{}", "a".repeat(200), "b".repeat(259 - 204));
        assert_eq!(longest.len() - 4, 259);
        assert_eq!(plain_windows_path(&longest), Some(&longest[4..]));
        let too_long = format!("{longest}b");
        assert_eq!(plain_windows_path(&too_long), None);
        // 😁 is two code units
        let too_long_in_utf16 = format!(r"\\?\C:\{}\{}", "a".repeat(200), "😁".repeat(28));
        assert_eq!(plain_windows_path(&too_long_in_utf16), None);
    }

    #[test]
    fn a_name_longer_than_255_keeps_its_prefix() {
        let name = "a".repeat(255);
        let path = format!(r"\\?\C:\{name}");
        assert_eq!(plain_windows_path(&path), Some(&path[4..]));
        assert_eq!(plain_windows_path(&format!("{path}a")), None);
    }
}

/// `current_dir`, which `cmd` takes the workspace folder from: the process's folder, with `/` between names.
#[test]
fn the_current_folder_is_the_processs() -> Result<(), anyhow::Error> {
    let dir = current_dir()?;
    assert!(dir.components().eq(std::env::current_dir()?.components()), "{}", dir.display());
    #[cfg(windows)]
    assert!(!text(dir).contains('\\'));
    Ok(())
}

/// `paths::rename`, which renames through a free name only when the two paths are one file under names that differ
/// by case, and otherwise does what `std::fs::rename` does.
mod rename {
    use common::paths::rename;

    fn names(dir: &std::path::Path) -> Result<Vec<String>, anyhow::Error> {
        let mut names = std::fs::read_dir(dir)?
            .map(|entry| Ok(entry?.file_name().into_string().expect("UTF-8")))
            .collect::<Result<Vec<_>, std::io::Error>>()?;
        names.sort();
        Ok(names)
    }

    #[test]
    fn renames_a_file_into_another_folder_over_what_is_there() -> Result<(), anyhow::Error> {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("a.txt"), "a")?;
        std::fs::create_dir(dir.path().join("d"))?;
        std::fs::write(dir.path().join("d/b.txt"), "b")?;

        rename(&dir.path().join("a.txt"), &dir.path().join("d/b.txt"))?;
        assert_eq!(names(dir.path())?, ["d"]);
        assert_eq!(names(&dir.path().join("d"))?, ["b.txt"]);
        assert_eq!(std::fs::read_to_string(dir.path().join("d/b.txt"))?, "a");
        Ok(())
    }

    /// Renaming through a free name would leave the file under that name when the second step fails
    #[test]
    fn a_rename_that_fails_leaves_the_file_where_it_was() -> Result<(), anyhow::Error> {
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("a.txt"), "a")?;
        std::fs::create_dir(dir.path().join("d"))?;
        std::fs::write(dir.path().join("d/x.txt"), "x")?;

        assert!(rename(&dir.path().join("a.txt"), &dir.path().join("d")).is_err());
        assert_eq!(names(dir.path())?, ["a.txt", "d"]);
        assert_eq!(names(&dir.path().join("d"))?, ["x.txt"]);
        assert_eq!(std::fs::read_to_string(dir.path().join("a.txt"))?, "a");
        Ok(())
    }
}
