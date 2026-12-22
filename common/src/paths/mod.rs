//! Files and folders: where a workspace and a server keep theirs, turning paths in a workspace into paths on disk and
//! back, writing and deleting the files of commits, and whether a name can be part of a path in a commit, which every
//! client writes under its workspace folder.
//!
//! [`component()`] and [`component_is_windows_device()`], which check names that come from other users before they're
//! written to disk, are adapted from the `path` module of `gix-validate` 0.13.2
//! (<https://github.com/GitoxideLabs/gitoxide>, by Sebastian Thiel and the gitoxide contributors), used under the MIT
//! license in `LICENSE-MIT` in this folder; the crate is licensed MIT OR Apache-2.0. Its `reference`, `tag` and
//! `submodule` modules check Git names PolymerVCS doesn't have, so they weren't copied. Changes from it:
//! - It protects the workspace's `.pvcs` folder instead of Git's `.git`, and has no `.gitmodules` checks, as
//!   commits have no symbolic links or submodules.
//! - Every protection is always on, whatever system runs it: a commit made on one system is written on all of them.
//!   So there's no `Options`, and no `Mode`.
//! - Names are `&str`, as each name in a [`RepoPath`] is a `String`.
//! - `.pvcs` is matched in any case by Unicode's rules, not only ASCII's, so `.pvcſ` (a long s) is `.pvcs` too, as
//!   file systems that fold case by Unicode's rules read it. Windows short names `PVCS~<n>` are refused for any `n`,
//!   not only `1`.
//! - `.pvcsignore` spelled any other way that HFS+ reads as it (another case, or with characters it ignores) is
//!   refused, so a commit can't hold a file that looks like a folder's ignore rules but isn't, or that some systems
//!   would write over them.
//! - The messages are written to follow the name they're about.

mod repopath;

pub use repopath::{RepoPath, parent_paths};

#[cfg(feature = "non-wasm")]
use std::path::{Path, PathBuf};

use unicase::UniCase;
use unicode_normalization::UnicodeNormalization;

#[cfg(feature = "non-wasm")]
use path_slash::PathBufExt;
#[cfg(feature = "non-wasm")]
use tokio::{fs::create_dir_all, io::AsyncWriteExt};
#[cfg(feature = "non-wasm")]
use toasty_driver_turso::Turso;

#[cfg(feature = "non-wasm")]
use crate::{BLOBS_DIR, DB_DIR, DB_PATH, PVCS_ROOT_DIR, WORKSPACE_DB_PATH, db::{blob::{Blob, BlobId}, file::FileEntry}, migrations::{WORKSPACE_MIGRATIONS, migrate}, workspace::ignore::Ignore, workspace_models};
#[cfg(feature = "server")]
use crate::{AUTH_DB_PATH, AUTH_DIR, AUTH_SECRET_PATH, PVCS_SERVER_DIR};

#[cfg(feature = "non-wasm")]
pub fn current_dir() -> Result<PathBuf, anyhow::Error> {
    Ok(PathBuf::from(String::from(std::env::current_dir()?.to_slash_lossy())))
}

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn full_path(workspace_dir: &Path, file_path: &[String]) -> PathBuf {
    workspace_absolute_path(workspace_dir, file_path)
}

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn root_dir(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).to_slash_lossy()))
}

// Its leading dot hides it on Linux and macOS, but Windows goes by the hidden attribute. Failing to set it, like on
// a drive that doesn't support it, leaves the workspace working.
#[cfg(all(feature = "non-wasm", windows))]
pub fn hide_root_dir(workspace_dir: &Path) {
    let root_dir = root_dir(workspace_dir);
    let hidden = hf::is_hidden(&root_dir).and_then(|hidden| match hidden {
        true => Ok(()),
        false => hf::hide(&root_dir),
    });
    if let Err(err) = hidden {
        dioxus::prelude::warn!("Couldn't hide {}: {err}", root_dir.display());
    }
}

#[cfg(all(feature = "non-wasm", not(windows)))]
pub fn hide_root_dir(_workspace_dir: &Path) {}

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn db_path(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(DB_DIR).join(DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn db_dir(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(DB_DIR).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn workspace_db_path(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(WORKSPACE_DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub async fn create_workspace_db(workspace_dir: &Path) -> Result<toasty::Db, anyhow::Error> {
    let workspace_db_path = workspace_db_path(workspace_dir);
    create_parent_dir(&workspace_db_path).await?;
    let workspace_db = toasty::Db::builder()
        .models(workspace_models())
        .build(Turso::file(&workspace_db_path))
        .await?;
    migrate(&workspace_db, &WORKSPACE_MIGRATIONS).await?;
    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn workspace_exists(workspace_dir: &Path) -> bool {
    workspace_db_path(workspace_dir).try_exists().unwrap_or(false)
}

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn blobs_dir(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(BLOBS_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
#[must_use]
pub fn server_dir() -> PathBuf {
    #[expect(clippy::expect_used, reason = "the server keeps its data in the home folder, so can't start without one")]
    let home_dir = dirs::home_dir().expect("Failed to find the home folder for the server's data");
    PathBuf::from(String::from(home_dir.join(PVCS_SERVER_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
#[must_use]
pub fn server_db_dir(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(DB_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
#[must_use]
pub fn server_db_path(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(DB_DIR).join(DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "server")]
#[must_use]
pub fn server_blobs_dir(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(BLOBS_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
#[must_use]
pub fn server_auth_dir(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(AUTH_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
#[must_use]
pub fn server_auth_db_path(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(AUTH_DIR).join(AUTH_DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "server")]
#[must_use]
pub fn server_auth_secret_path(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(AUTH_DIR).join(AUTH_SECRET_PATH).to_slash_lossy()))
}

/// Where `path` is on disk in the workspace folder `workspace_dir`: each name a folder in the last, with `/` between
/// them on every system, as the workspace's other paths are.
#[cfg(feature = "non-wasm")]
#[must_use]
pub fn workspace_absolute_path(workspace_dir: &Path, path: &[String]) -> PathBuf {
    let mut absolute_path = workspace_dir.to_path_buf();
    absolute_path.extend(path);
    PathBuf::from(String::from(absolute_path.to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
// A path that isn't under the workspace folder, or leaves it with `..`, is an error. A file watcher can report one:
// macOS reports paths with symbolic links resolved, so under another path than the workspace folder's if it was opened
// through a link.
pub fn workspace_relative_path(workspace_dir: &Path, file_path: &Path) -> Result<PathBuf, anyhow::Error> {
    match file_path.strip_prefix(workspace_dir) {
        Ok(relative_path) if relative_path.components().all(|component| matches!(component, std::path::Component::Normal(_))) => Ok(relative_path.to_path_buf()),
        _ => Err(anyhow::anyhow!("{} isn't in the workspace {}", file_path.display(), workspace_dir.display())),
    }
}

#[cfg(feature = "non-wasm")]
/// [`workspace_relative_path`] as a commit and pending files name it: the names it's made of. A name that isn't valid
/// UTF-8 is an error.
pub fn workspace_repo_path(workspace_dir: &Path, file_path: &Path) -> Result<RepoPath, anyhow::Error> {
    let relative_path = workspace_relative_path(workspace_dir, file_path)?;
    RepoPath::from_relative(&relative_path).map_err(|_| anyhow::anyhow!("{} isn't valid UTF-8", file_path.display()))
}

#[cfg(feature = "non-wasm")]
/// [`workspace_repo_path`], but a name that isn't valid UTF-8 has what isn't replaced by `�`. Only for matching ignore
/// rules against a path that can't be pending.
pub fn workspace_repo_path_lossy(workspace_dir: &Path, file_path: &Path) -> Result<RepoPath, anyhow::Error> {
    let relative_path = workspace_relative_path(workspace_dir, file_path)?;
    Ok(relative_path.iter().map(|name| name.to_string_lossy().into_owned()).collect())
}

#[cfg(feature = "non-wasm")]
/// [`workspace_repo_path`] for a file that could be pending, which only a name a commit can have can be: one
/// [`component()`] refuses is an error too, naming the file. What finds one on disk leaves it alone if it's ignored.
pub fn workspace_relative_pending_path(workspace_dir: &Path, file_path: &Path) -> Result<RepoPath, anyhow::Error> {
    let path = workspace_repo_path(workspace_dir, file_path)?;
    match path.iter().find_map(|name| component(name).err().map(|err| (name, err))) {
        Some((name, err)) => Err(anyhow::anyhow!("{} can't be committed: {name:?} {err}", file_path.display())),
        None => Ok(path),
    }
}

#[cfg(feature = "non-wasm")]
pub async fn write_file_entry(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, file_entry: FileEntry) -> Result<(), anyhow::Error> {
    match file_entry {
        FileEntry::File(blob_ids) => write_file_entry_file(absolute_workspace_file_path, blobs_dir, &blob_ids).await?,
        FileEntry::Directory => {
            let was_there = tokio::fs::symlink_metadata(&absolute_workspace_file_path).await.is_ok();
            create_dir_all(&absolute_workspace_file_path).await?;
            if was_there {
                rename_to_written_case(&absolute_workspace_file_path)?;
            }
        },
    }
    Ok(())
}

// Where file systems ignore case (as they usually do on Windows and macOS), a folder written where one is already there
// in another case (`dir` where `Dir` is) would keep the name it has, as happens when a commit renames a folder only by
// case and the folder stays for the ignored files in it. So the folder is renamed to the name written.
#[cfg(feature = "non-wasm")]
fn rename_to_written_case(path: &Path) -> Result<(), anyhow::Error> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return Ok(()); };
    let mut entries = std::fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
    if entries.iter().any(|entry| entry.file_name() == name) { return Ok(()); }
    // Opens what's in the folder, so only once the name is known to differ
    entries.retain(|entry| same_file::is_same_file(entry.path(), path).unwrap_or(false));
    match entries.as_slice() {
        [entry] => rename(&entry.path(), path),
        _ => Ok(()),
    }
}

/// Renames `from` to `to`, as [`std::fs::rename`] does, also when they're one path where file systems ignore case
/// (`a.txt` to `A.txt`): Linux's case-folding folders take that as a rename to itself, which does nothing, so it's
/// renamed in two steps, through a name that's free.
#[cfg(feature = "non-wasm")]
pub fn rename(from: &Path, to: &Path) -> Result<(), anyhow::Error> {
    let to_name = to.file_name().ok_or_else(|| anyhow::anyhow!("{} has no name", to.display()))?;
    if from.file_name() == Some(to_name) || !same_file::is_same_file(from, to).unwrap_or(false) {
        return Ok(std::fs::rename(from, to)?);
    }

    let folder = to.parent().ok_or_else(|| anyhow::anyhow!("{} isn't in a folder", to.display()))?;
    let free_path = (0..).map(|i| {
        let mut free_name = to_name.to_os_string();
        free_name.push(format!(".rename{i}"));
        folder.join(free_name)
    }).find(|free_path| matches!(std::fs::symlink_metadata(free_path), Err(err) if err.kind() == std::io::ErrorKind::NotFound));
    let free_path = free_path.ok_or_else(|| anyhow::anyhow!("No free name to rename {} through", from.display()))?;
    std::fs::rename(from, &free_path)?;
    Ok(std::fs::rename(&free_path, to)?)
}

/// Makes the folders `path` is in, as `create_dir_all` does. A path with no parent (a root) has none to make.
#[cfg(feature = "non-wasm")]
pub async fn create_parent_dir(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(parent) => create_dir_all(parent).await,
        None => Ok(()),
    }
}

#[cfg(feature = "non-wasm")]
pub async fn write_file_entry_file(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, blob_ids: &Vec<BlobId>) -> Result<(), anyhow::Error> {
    // This all could probably be optimized
    // Every blob is checked first, as creating the file empties what was there: a missing blob leaves it as it was
    for blob_id in blob_ids {
        if !blobs_dir.join(blob_id.path()).try_exists()? {
            return Err(anyhow::anyhow!("Blob {:?} not found", blob_id));
        }
    }
    create_parent_dir(&absolute_workspace_file_path).await?;
    let mut new_file = tokio::fs::File::create(&absolute_workspace_file_path).await?;
    for blob_id in blob_ids {
        let blob =  Blob::read(blob_id, &blobs_dir).ok_or_else(|| anyhow::anyhow!("Blob {:?} not found", blob_id))?;
        new_file.write_all(&blob.bytes).await?;
    }
    new_file.flush().await?;
    Ok(())
}

#[cfg(feature = "non-wasm")]
pub async fn delete_file_entry(absolute_workspace_file_path: PathBuf) -> Result<(), anyhow::Error> {
    if absolute_workspace_file_path.is_dir() {
        tokio::fs::remove_dir_all(absolute_workspace_file_path).await?;
    } else {
        tokio::fs::remove_file(absolute_workspace_file_path).await?;
    }
    Ok(())
}

// Like delete_file_entry, but a folder keeps what's in it that's ignored and not tracked, and the folders that's in.
// `tracked` holds what's tracked at or under `path` (any other paths in it don't matter), which goes whatever the rules
// say: ignoring never applies to what's tracked, as with git, so a committed file a rule added since matches still goes
// with its folder. A file at `path` goes in any case. Writing something else in place of what's kept has to delete it
// first.
#[cfg(feature = "non-wasm")]
pub fn delete_file_entry_except_ignored(workspace_dir: &Path, ignore: &mut Ignore, path: &[String], tracked: &std::collections::HashSet<RepoPath>) -> Result<(), anyhow::Error> {
    let absolute_path = workspace_absolute_path(workspace_dir, path);
    let is_dir = std::fs::symlink_metadata(&absolute_path)?.is_dir();
    // Checked before anything is removed, which also reads the rules that apply here first: `ignore` keeps them, so a
    // .pvcsignore removed here still decides what's kept in later calls
    let is_ignored = ignore.is_ignored(path, is_dir);
    return match is_dir {
        // Everything in an ignored folder that isn't tracked is ignored too
        true if is_ignored && !tracked.contains(path) => Ok(()),
        true => delete_folder_except_ignored(ignore, tracked, &absolute_path, path, is_ignored),
        // `path` is tracked, and ignoring never applies to tracked files
        false => remove_non_folder(&absolute_path),
    };

    // `in_ignored` when the folder is ignored, so what's in it that isn't tracked is ignored too
    fn delete_folder_except_ignored(ignore: &mut Ignore, tracked: &std::collections::HashSet<RepoPath>, absolute_path: &std::path::Path, path: &[String], in_ignored: bool) -> Result<(), anyhow::Error> {
        for entry in std::fs::read_dir(absolute_path)? {
            let entry = entry?;
            // A name that isn't valid UTF-8, or that no commit can have, can't be pending, so nothing says it would be
            // lost: kept, like what's ignored
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else { continue; };
            if component(&name).is_err() { continue; }
            let child_path = RepoPath::from(path).join(name);
            let is_dir = entry.file_type()?.is_dir();
            let is_ignored = in_ignored || ignore.matches(&child_path, is_dir);
            if is_ignored && !tracked.contains(&child_path) { continue; }
            match is_dir {
                true => delete_folder_except_ignored(ignore, tracked, &entry.path(), &child_path, is_ignored)?,
                false => remove_non_folder(&entry.path())?,
            }
        }
        match std::fs::remove_dir(absolute_path) {
            Err(err) if err.kind() == std::io::ErrorKind::DirectoryNotEmpty => Ok(()),
            result => Ok(result?),
        }
    }

    // A file, or a symbolic link, which removing doesn't follow
    fn remove_non_folder(absolute_path: &std::path::Path) -> Result<(), anyhow::Error> {
        match absolute_path.is_dir() {
            true => std::fs::remove_dir_all(absolute_path)?,
            false => std::fs::remove_file(absolute_path)?,
        }
        Ok(())
    }
}

// Adapted from `gix-validate` (see the module docs).

pub mod component {
    /// Why [`component()`](super::component()) refused a name. Its message follows the name, as in
    /// `format!("{name:?} {err}")`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Error {
        Empty,
        PathSeparator,
        WindowsPathPrefix,
        WindowsReservedName,
        WindowsIllegalCharacter,
        DotPvcsDir,
        PvcsIgnoreSpelling,
        Relative,
    }

    impl std::fmt::Display for Error {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Error::Empty => write!(f, "is empty: a path can't start or end with `/`, or have two together"),
                Error::PathSeparator => write!(f, r"has a `/` or `\`, which separate folders"),
                Error::WindowsPathPrefix => write!(f, "starts with a drive on Windows"),
                Error::WindowsReservedName => write!(f, "is a device on Windows"),
                Error::WindowsIllegalCharacter => write!(
                    f,
                    r#"can't be written on Windows, which refuses names ending in a dot or space, or with control characters or any of <>:"|?*"#
                ),
                Error::DotPvcsDir => write!(f, "names the workspace's `.pvcs` folder on some systems"),
                Error::PvcsIgnoreSpelling => write!(
                    f,
                    "is `.pvcsignore` spelled another way: only `.pvcsignore` holds ignore rules, and some systems would write one over the other"
                ),
                Error::Relative => write!(f, "names the folder it's in, or the one above it"),
            }
        }
    }

    impl std::error::Error for Error {}
}

/// Checks that `input` can be one name in a path in a commit: on no system can it lead out of the folder it's written
/// in, name the workspace's `.pvcs` folder, or fail to be written.
pub fn component(input: &str) -> Result<&str, component::Error> {
    if input.is_empty() {
        return Err(component::Error::Empty);
    }
    if input == ".." || input == "." {
        return Err(component::Error::Relative);
    }
    if input.contains(['/', '\\']) {
        return Err(component::Error::PathSeparator);
    }
    if input.chars().nth(1) == Some(':') {
        return Err(component::Error::WindowsPathPrefix);
    }
    if is_dot_pvcs(input) {
        return Err(component::Error::DotPvcsDir);
    }
    if let Some(err) = check_win_devices_and_illegal_characters(input) {
        return Err(err);
    }
    // Only a file named exactly `.pvcsignore` holds a folder's ignore rules, on every system. Where file systems
    // ignore case, any other spelling of it would be written over the folder's `.pvcsignore`, or that over it.
    if input != ".pvcsignore" && is_dot_hfs(input, ".PVCSIGNORE") {
        return Err(component::Error::PvcsIgnoreSpelling);
    }
    Ok(input)
}

/// Refuses a path no commit may have. Every client writes a commit's paths under its workspace folder, so a path
/// that, on any system, would be written outside that folder or into its `.pvcs` folder would let one commit
/// overwrite other users' files or their workspace database, and one that Windows can't write would stop every
/// Windows client from syncing, switching or merging it. The server checks the paths of each commit it's sent,
/// and clients check what they sync, in case a server didn't.
///
/// A path is the names of the folders it's in, then its own, relative to the workspace folder; the root has no
/// names. Each name is checked by [`component()`], on every system.
pub fn check_path(path: &[String]) -> Result<(), anyhow::Error> {
    for name in path {
        if let Err(err) = component(name) {
            return Err(anyhow::anyhow!("The path {:?} can't be committed: {name:?} {err}", path.join("/")));
        }
    }
    Ok(())
}

/// Whether some system reads `name` as the workspace's `.pvcs` folder: `.pvcs` in any case, or as NTFS or HFS+ also
/// read it. [`component()`] refuses these names, and they're always ignored.
#[must_use]
pub fn is_dot_pvcs(name: &str) -> bool {
    is_dot_hfs(name, ".PVCS") || is_dot_pvcs_ntfs(name)
}

/// What's left of `name` once case and Unicode normalization are taken away, so two names with the same key are one
/// name on some file system: `README.md` and `Readme.md`, `straße` and `STRASSE`, or `é` as one code point and as two.
/// It's Unicode's canonical caseless match (full case folding between canonical decompositions), the strictest of
/// what APFS, NTFS and Linux's case-folding folders ignore, so a name no other name in its folder shares a key with
/// keeps its own file everywhere. HFS+'s ignorable code points still count, as only macOS before 2017 skips them.
#[must_use]
pub fn name_key(name: &str) -> String {
    // Folding can leave marks out of their canonical order (the combining iota subscript, U+0345, folds to a plain
    // `ι`), so the folded name is decomposed again, as Unicode's definition does. An ASCII name has nothing to
    // decompose.
    if name.is_ascii() { return name.to_ascii_lowercase(); }
    UniCase::unicode(name.nfd().collect::<String>()).to_folded_case().nfd().collect()
}

/// [`name_key()`] of each name in `path`, so a folder's key is the start of the key of what's in it.
#[must_use]
pub fn path_key(path: &[String]) -> RepoPath {
    path.iter().map(|name| name_key(name)).collect()
}

/// Return `true` if the path component at `input` looks like a Windows device, like `CON`
/// or `LPT1` (case-insensitively).
///
/// This is relevant only on Windows, where one may be tricked into reading or writing to such devices.
/// When reading from `CON`, a console-program may block until the user provided input.
#[must_use]
pub fn component_is_windows_device(input: &str) -> bool {
    is_win_device(input.as_bytes())
}

/// `path` without the `\\?\` prefix `std::fs::canonicalize` gives on Windows (`\\?\C:\Users\me` is `C:\Users\me`),
/// where the plain path names the same file; otherwise `None`. Windows takes a path with the prefix exactly as it is,
/// and reads a plain one differently in places: it drops a name's trailing dots and spaces, takes a device name like
/// `CON` (with any extension) for the device, resolves `.` and `..`, and stops at 259 characters. So only a path on a
/// drive letter whose names all mean the same either way is given; network paths (`\\?\UNC\...`) keep the prefix.
/// It reads `\` as the separator on any system, though only Windows gives such paths.
#[must_use]
pub fn plain_windows_path(path: &str) -> Option<&str> {
    let plain = path.strip_prefix(r"\\?\")?;
    let names = plain.strip_prefix(|drive: char| drive.is_ascii_alphabetic())?.strip_prefix(r":\")?;
    // `MAX_PATH` counts the closing nul, in UTF-16 code units
    if plain.encode_utf16().count() >= 260 {
        return None;
    }
    // The drive's root (`C:\`) has no names
    if names.is_empty() {
        return Some(plain);
    }
    let plain_name = |name: &str| {
        !matches!(name, "" | "." | "..")
            && name.encode_utf16().count() <= 255
            && !name.contains('/')
            && check_win_devices_and_illegal_characters(name).is_none()
    };
    names.split('\\').all(plain_name).then_some(plain)
}

fn is_win_device(input: &[u8]) -> bool {
    let Some(in3) = input.get(..3) else { return false };
    if in3.eq_ignore_ascii_case(b"AUX") && is_done_windows(input.get(3..)) {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"NUL") && is_done_windows(input.get(3..)) {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"PRN") && is_done_windows(input.get(3..)) {
        return true;
    }
    // Note that the following allows `COM0`, even though `LPT0` is not allowed.
    // Even though tests seem to indicate that neither `LPT0` nor `COM0` are valid
    // device names, it's unclear this truly is the case in all possible versions and editions
    // of Windows.
    // Hence, justification for this asymmetry is merely to do exactly the same as Git does,
    // and to have exactly the same behaviour during validation (for worktree-writes).
    if in3.eq_ignore_ascii_case(b"COM")
        && input.get(3).is_some_and(|n| *n >= b'1' && *n <= b'9')
        && is_done_windows(input.get(4..))
    {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"LPT")
        && input.get(3).is_some_and(u8::is_ascii_digit)
        && is_done_windows(input.get(4..))
    {
        return true;
    }
    if in3.eq_ignore_ascii_case(b"CON")
        && (is_done_windows(input.get(3..))
            || (input.get(3..6).is_some_and(|n| n.eq_ignore_ascii_case(b"IN$")) && is_done_windows(input.get(6..)))
            || (input.get(3..7).is_some_and(|n| n.eq_ignore_ascii_case(b"OUT$")) && is_done_windows(input.get(7..))))
    {
        return true;
    }
    false
}

fn check_win_devices_and_illegal_characters(input: &str) -> Option<component::Error> {
    let input = input.as_bytes();
    if is_win_device(input) {
        return Some(component::Error::WindowsReservedName);
    }
    if input.iter().any(|b| *b < 0x20 || b":<>\"|?*".contains(b)) {
        return Some(component::Error::WindowsIllegalCharacter);
    }
    if input.ends_with(b".") || input.ends_with(b" ") {
        return Some(component::Error::WindowsIllegalCharacter);
    }
    None
}

/// Whether HFS+ reads `input` as `name`, which is given in upper case.
fn is_dot_hfs(input: &str, name: &str) -> bool {
    let input = input.chars().filter(|c| match *c as u32 {
        // Case-insensitive HFS+ skips these code points as "ignorable" when comparing filenames. See:
        // https://github.com/git/git/commit/6162a1d323d24fd8cbbb1a6145a91fb849b2568f
        // https://developer.apple.com/library/archive/technotes/tn/tn1150.html#StringComparisonAlgorithm
        // https://github.com/apple-oss-distributions/hfs/blob/main/core/UCStringCompareData.h
            0x200c | // ZERO WIDTH NON-JOINER
            0x200d | // ZERO WIDTH JOINER
            0x200e | // LEFT-TO-RIGHT MARK
            0x200f | // RIGHT-TO-LEFT MARK
            0x202a | // LEFT-TO-RIGHT EMBEDDING
            0x202b | // RIGHT-TO-LEFT EMBEDDING
            0x202c | // POP DIRECTIONAL FORMATTING
            0x202d | // LEFT-TO-RIGHT OVERRIDE
            0x202e | // RIGHT-TO-LEFT OVERRIDE
            0x206a | // INHIBIT SYMMETRIC SWAPPING
            0x206b | // ACTIVATE SYMMETRIC SWAPPING
            0x206c | // INHIBIT ARABIC FORM SHAPING
            0x206d | // ACTIVATE ARABIC FORM SHAPING
            0x206e | // NATIONAL DIGIT SHAPES
            0x206f | // NOMINAL DIGIT SHAPES
            0xfeff => false, // ZERO WIDTH NO-BREAK SPACE
            _ => true
        });
    input.flat_map(char::to_uppercase).eq(name.chars())
}

/// Whether NTFS reads `input` as `.pvcs`: its name in any case, or its short name `PVCS~<n>`, followed by nothing
/// but dots and spaces (which Windows drops), up to the end or a `:` (which starts a data stream).
fn is_dot_pvcs_ntfs(input: &str) -> bool {
    if let Some(rest) = strip_prefix_ignoring_case(input, ".PVCS") {
        return is_done_ntfs(Some(rest.as_bytes()));
    }
    if let Some(rest) = strip_prefix_ignoring_case(input, "PVCS~") {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        return digits > 0 && is_done_ntfs(rest.as_bytes().get(digits..));
    }
    false
}

/// What follows the start of `input` that reads as `prefix` (in upper case) in any case, by Unicode's rules.
fn strip_prefix_ignoring_case<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let mut prefix = prefix.chars().peekable();
    let mut rest = input.chars();
    while prefix.peek().is_some() {
        for upper in rest.next()?.to_uppercase() {
            if prefix.next() != Some(upper) {
                return None;
            }
        }
    }
    Some(rest.as_str())
}

/// Check if trailing filename bytes leave a match to special files like `.pvcs` unchanged in NTFS.
fn is_done_ntfs(input: Option<&[u8]>) -> bool {
    // Skip spaces and dots. Then return true if we are at the end or a colon.
    let Some(input) = input else { return true };
    for b in input {
        if *b == b':' {
            return true;
        }
        if *b != b' ' && *b != b'.' {
            return false;
        }
    }
    true
}

/// Check if trailing filename bytes leave a match to Windows reserved device names unchanged.
fn is_done_windows(input: Option<&[u8]>) -> bool {
    // Skip spaces. Then return true if we are at the end or a dot or colon.
    let Some(input) = input else { return true };
    let skip = input.iter().take_while(|b| **b == b' ').count();
    let Some(next) = input.get(skip) else { return true };
    *next == b'.' || *next == b':'
}
