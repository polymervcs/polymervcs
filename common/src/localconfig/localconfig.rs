use std::{
   collections::HashMap,
   ffi::{OsStr, OsString},
   fs,
   io::{self, Write},
   path::{Path, PathBuf},
   sync::OnceLock,
};

use anyhow::Context;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{auth::validation::serverurl::ServerUrl, localconfig::root_dir};

use super::{difftool::DiffTool, mergetool::MergeTool};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Store)]
pub enum GuiState {
   #[default]
   SignedOut,
   SignedIn(SignedInState),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Store)]
pub struct SignedInState {
   pub server_url: ServerUrl,
   pub gui_view: GuiViewState,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Store)]
#[serde(default)]
pub struct WorkspaceViewState {
   pub workspace_dir: PathBuf,
   pub changed_items_expanded: bool,
   pub added_items_expanded: bool,
   pub deleted_items_expanded: bool,
   pub renamed_items_expanded: bool,
}

// Lowercase for the same reason as `GuiState`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Store)]
pub enum GuiViewState {
   #[default]
   Home,
   Workspace(WorkspaceViewState),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Store)]
#[serde(default)]
pub struct LocalConfig {
   // Sessions are never kept here, only in the OS' keyring (see `client::sessionstore`).

   // Most recently opened first.
   #[serde(default)]
   pub workspaces: Vec<PathBuf>,

   #[serde(default)]
   pub gui_state: GuiState,
   #[serde(default)]
   pub merge_tool: Option<MergeTool>,
   #[serde(default)]
   pub diff_tool: Option<DiffTool>,
   #[serde(default)]
   pub column_widths: HashMap<String, Vec<f64>>,
}

/// The config's path, worked out the first time it's needed. Tests set it first, with `LocalConfig::use_path_for_tests`.
static CONFIG_PATH: OnceLock<PathBuf> = OnceLock::new();

impl LocalConfig {
   pub fn path() -> PathBuf {
      CONFIG_PATH.get_or_init(|| root_dir().join("config.json")).clone()
   }

   /// Makes [`path`](Self::path) return `path` for the rest of the process, so a test never touches the real config.
   ///
   /// Fails when the path was already set or used, since that may have read or written the real config. It's set once
   /// per process, which suits nextest, since it runs each test in its own process. Tests use `testing::TestHome`
   /// rather than calling this directly.
   #[cfg(any(test, feature = "test-util"))]
   pub fn use_path_for_tests(path: PathBuf) -> Result<(), anyhow::Error> {
      CONFIG_PATH.set(path).map_err(|_| anyhow::anyhow!("The local config's path was already set or used in this process"))
   }

   pub fn read(config_path: &Path) -> Result<Self, anyhow::Error> {
      Self::ensure_exists(config_path)?;
      let config_str = Self::retry_while_replaced(|| fs::read_to_string(config_path)).with_context(|| format!("Failed to read local config {}", config_path.display()))?;
      serde_json::from_str::<Self>(&config_str).with_context(|| format!("Failed to parse local config {}", config_path.display()))
   }

   pub fn read_or_recover(config_path: &Path) -> Self {
      match Self::read(config_path) {
         Ok(config) => config,
         Err(err) => {
            error!("{err:#}");
            let backup_path = config_path.with_extension("json.bak");
            match fs::rename(config_path, &backup_path) {
               Ok(()) => {
                  // The backup may still hold tokens, so keep it as private as the config
                  #[cfg(unix)]
                  {
                     use std::os::unix::fs::PermissionsExt;
                     if let Err(err) = fs::set_permissions(&backup_path, fs::Permissions::from_mode(0o600)) {
                        error!("Failed to make {} private: {err}", backup_path.display());
                     }
                  }
                  warn!("Moved unreadable local config to {}", backup_path.display())
               },
               Err(err) => error!("Failed to back up unreadable local config: {err}"),
            }
            Self::default()
         }
      }
   }

   /// Writes the config to a new file beside it, then renames that over it, so a write that fails partway leaves the
   /// config as it was, and a reader (the GUI's watcher, `cmd`) never sees it half-written. Since that replaces the
   /// file, anything watching the config has to watch its folder (see [`resolved_path`](Self::resolved_path)).
   pub fn write(&self, config_path: &Path) -> Result<(), anyhow::Error> {
      let real_path = Self::resolved_path(config_path)?;
      let name = real_path.file_name().with_context(|| format!("Local config {} has no file name", real_path.display()))?;
      // Absolute, so it has a folder
      let folder = real_path.parent().with_context(|| format!("Local config {} has no folder", real_path.display()))?;
      Self::create_folder(folder).with_context(|| format!("Failed to create local config folder {}", folder.display()))?;
      // Writing in place refused a read-only config, so keep refusing it rather than replace it
      if fs::metadata(&real_path).is_ok_and(|metadata| metadata.permissions().readonly()) {
         anyhow::bail!("Local config {} is read-only", real_path.display());
      }
      let config_str = serde_json::to_string_pretty(self)?;
      Self::write_beside(&real_path, name, folder, config_str.as_bytes())
         .with_context(|| format!("Failed to write local config {}", real_path.display()))
   }

   /// The file the config is really in: `config_path` made absolute, with links at the file followed (through chains,
   /// and to a file that isn't there yet if its folder is), or the link itself when its target's folder doesn't exist
   /// either. [`write`](Self::write) replaces that file, so a config kept elsewhere through a link (in a folder of
   /// dotfiles, say) stays there, and the link stays a link, as `git config` does. On Windows it's a plain path
   /// (`C:\...`), not `\\?\C:\...`, where that names the same file.
   ///
   /// Nothing is canonicalized. Links in the folders on the way are left in the path, where the system follows them, so
   /// a `.pvcs` folder that's a link is written through. A relative link target is joined on as it is, `..` and all,
   /// since taking `..` out by hand would be wrong after a folder that's a link. Canonicalizing raced with other
   /// writers: one making or removing the file left a trailing separator or links unresolved (B38), and on Windows one
   /// replacing it gave the replaced file's path in `\$Extend\$Deleted` (B40).
   pub fn resolved_path(config_path: &Path) -> Result<PathBuf, anyhow::Error> {
      let resolved = Self::follow_links(config_path).with_context(|| format!("Failed to resolve local config {}", config_path.display()))?;
      // A link's target can be stored as `\\?\C:\...`
      #[cfg(windows)]
      let resolved = match resolved.to_str().and_then(crate::paths::plain_windows_path).map(PathBuf::from) {
         Some(plain) => plain,
         None => resolved,
      };
      Ok(resolved)
   }

   fn follow_links(config_path: &Path) -> io::Result<PathBuf> {
      // As many links as Linux follows before giving up with `ELOOP`
      const MAX_LINKS: usize = 40;
      let mut path = std::path::absolute(config_path)?;
      let mut links = 0;
      loop {
         let target = match fs::read_link(&path) {
            Ok(target) => target,
            // Not a link (or not there): unless it still is one, which a link that can't be read would be
            Err(err) => match fs::symlink_metadata(&path) {
               Ok(metadata) if metadata.file_type().is_symlink() => return Err(err),
               _ => return Ok(path),
            },
         };
         links += 1;
         if links > MAX_LINKS {
            return Err(io::Error::other(format!("More than {MAX_LINKS} links to follow from {}", config_path.display())));
         }
         // A relative target is relative to the link's folder; an absolute one replaces it in `join`
         let target = std::path::absolute(path.parent().unwrap_or(Path::new("")).join(target))?;
         // A link into a folder that isn't there is taken as the config, so `write` replaces it with the file
         if !target.parent().is_some_and(Path::is_dir) {
            return Ok(path);
         }
         path = target;
      }
   }

   /// Makes the config's folder. On Windows, `CreateDirectoryW` can fail with "Access is denied" while another writer
   /// is making the same folder, and `create_dir_all` only lets that by when the folder can already be seen, so it's
   /// tried again for a moment.
   fn create_folder(folder: &Path) -> io::Result<()> {
      Self::retry_access_denied(|| fs::create_dir_all(folder))
   }

   /// Runs `op`, and on Windows runs it again for a moment while it fails with "Access is denied", which another writer
   /// at work on the same file or folder can cause for as long as it holds it open
   fn retry_access_denied<T>(op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
      Self::retry_on_windows(&[io::ErrorKind::PermissionDenied], op)
   }

   /// Runs `op`, and on Windows runs it again for a moment while it fails with "The system cannot find the file
   /// specified" or "Access is denied". Replacing a file isn't one step there as it is elsewhere: opening the config
   /// while another writer renames a new file over it can find no file at all, or the one being replaced (B91).
   fn retry_while_replaced<T>(op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
      Self::retry_on_windows(&[io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied], op)
   }

   /// Runs `op`, and on Windows runs it again, every 5 ms for up to 100 ms, while it fails with one of `kinds`
   fn retry_on_windows<T>(kinds: &[io::ErrorKind], mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
      let mut tries = 0;
      loop {
         match op() {
            Err(err) if cfg!(windows) && kinds.contains(&err.kind()) && tries < 20 => {
               tries += 1;
               std::thread::sleep(std::time::Duration::from_millis(5));
            },
            result => return result,
         }
      }
   }

   /// Writes `bytes` to a new file in `folder` (named like `.config.json.a1B2c3.tmp`), then renames it to `real_path`.
   /// The new file is readable and writable by the user only, since the config lists their servers and workspaces (on
   /// Windows the user profile's ACLs already keep other users out). It's removed if anything fails.
   fn write_beside(real_path: &Path, name: &OsStr, folder: &Path, bytes: &[u8]) -> io::Result<()> {
      let mut prefix = OsString::from(".");
      prefix.push(name);
      prefix.push(".");
      let mut file = tempfile::Builder::new().prefix(&prefix).suffix(".tmp").tempfile_in(folder)?;
      // `tempfile` creates it as 0600, which the umask can narrow
      #[cfg(unix)]
      {
         use std::os::unix::fs::PermissionsExt;
         file.as_file().set_permissions(fs::Permissions::from_mode(0o600))?;
      }
      file.write_all(bytes)?;
      // On disk before the rename, or a crash could leave the renamed file empty
      file.as_file().sync_all()?;
      // Not `persist`: on Windows it renames with `MoveFileExW`, which can't replace a file another handle has open (a
      // reader, the GUI's watcher, a virus scanner). When that's refused, `fs::rename` tries again with Windows' POSIX
      // rename where there is one, which can replace a file whose handles all let it be deleted. `keep` clears the
      // temporary-file attribute `tempfile` gives it on Windows, and stops it being deleted.
      let (file, temp_path) = file.keep()?;
      drop(file);
      // Another writer replacing the config at the same moment can hold it open without letting it be deleted, so
      // even the POSIX rename is refused until it's done
      let renamed = Self::retry_access_denied(|| fs::rename(&temp_path, real_path));
      if renamed.is_err() {
         #[expect(clippy::let_underscore_must_use, reason = "the rename's error is the one to give; failing to tidy up the temporary file only leaves it behind")]
         let _ = fs::remove_file(&temp_path);
      }
      renamed
   }

   pub fn ensure_exists(config_path: &Path) -> Result<(), anyhow::Error> {
      // Only missing once it stays missing: a config another writer is replacing can seem to be gone for a moment on
      // Windows, and writing the default then would replace the user's config (B91)
      let exists = Self::retry_while_replaced(|| match config_path.try_exists() {
         Ok(false) => Err(io::ErrorKind::NotFound.into()),
         result => result,
      });
      let exists = match exists {
         Err(err) if err.kind() == io::ErrorKind::NotFound => false,
         result => result.with_context(|| format!("Failed to check for local config {}", config_path.display()))?,
      };
      if !exists {
         LocalConfig::default().write(config_path)?;
      }
      Ok(())
   }
}
