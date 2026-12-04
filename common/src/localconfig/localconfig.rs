use std::{collections::HashMap, fs, io::Write, path::PathBuf};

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

impl LocalConfig {
   pub fn path() -> PathBuf {
      root_dir().join("config.json")
   }

   pub fn read(config_path: &PathBuf) -> Result<Self, anyhow::Error> {
      Self::ensure_exists(config_path)?;
      let config_str = fs::read_to_string(config_path).with_context(|| format!("Failed to read local config {}", config_path.display()))?;
      serde_json::from_str::<Self>(&config_str).with_context(|| format!("Failed to parse local config {}", config_path.display()))
   }

   pub fn read_or_recover(config_path: &PathBuf) -> Self {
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

   pub fn write(&self, config_path: &PathBuf) -> Result<(), anyhow::Error> {
      if let Some(parent) = config_path.parent() {
         fs::create_dir_all(parent)?;
      }
      let config_str = serde_json::to_string_pretty(self)?;
      let mut file = Self::open_private(config_path)?;
      Ok(file.write_all(config_str.as_bytes())?)
   }

   /// Opens the config for writing, readable and writable by the user only, since it lists their
   /// servers and workspaces. Tightens configs older versions left world-readable, with their tokens in them.
   fn open_private(config_path: &PathBuf) -> Result<fs::File, anyhow::Error> {
      let mut options = fs::OpenOptions::new();
      options.write(true).create(true).truncate(true);
      #[cfg(unix)]
      {
         use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
         options.mode(0o600);
         let file = options.open(config_path)?;
         // `mode` only applies when the file is created. It's truncated by now, so no tokens were exposed
         file.set_permissions(fs::Permissions::from_mode(0o600))?;
         Ok(file)
      }
      #[cfg(not(unix))]
      {
         // On Windows the user profile's ACLs already keep other users out
         Ok(options.open(config_path)?)
      }
   }

   pub fn ensure_exists(config_path: &PathBuf) -> Result<(), anyhow::Error> {
      if !config_path.try_exists()? {
         LocalConfig::default().write(config_path)?;
      }
      Ok(())
   }
}
#[cfg(all(test, unix))]
mod tests {
   use std::os::unix::fs::PermissionsExt;

   use super::*;

   fn mode(path: &PathBuf) -> u32 {
      fs::metadata(path).unwrap().permissions().mode() & 0o777
   }

   #[test]
   fn write_creates_a_private_config() {
      let dir = tempfile::tempdir().unwrap();
      let path = dir.path().join("config.json");
      LocalConfig::default().write(&path).unwrap();
      assert_eq!(mode(&path), 0o600);
      assert_eq!(LocalConfig::read(&path).unwrap(), LocalConfig::default());
   }

   #[test]
   fn write_makes_an_existing_config_private() {
      let dir = tempfile::tempdir().unwrap();
      let path = dir.path().join("config.json");
      fs::write(&path, "{ \"workspaces\": [\"/a/much/longer/path/than/the/default/config/has\"] }").unwrap();
      fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
      LocalConfig::default().write(&path).unwrap();
      assert_eq!(mode(&path), 0o600);
      // Truncated, not overwritten in place
      assert_eq!(LocalConfig::read(&path).unwrap(), LocalConfig::default());
   }

   #[test]
   fn sessions_left_by_older_versions_are_ignored_and_not_written_back() {
      let dir = tempfile::tempdir().unwrap();
      let path = dir.path().join("config.json");
      fs::write(&path, "{ \"sessions\": { \"x\": { \"refresh_token\": \"secret\" } }, \"workspaces\": [\"/a\"] }").unwrap();
      let config = LocalConfig::read(&path).unwrap();
      assert_eq!(config.workspaces, vec![PathBuf::from("/a")]);
      config.write(&path).unwrap();
      assert!(!fs::read_to_string(&path).unwrap().contains("secret"));
   }
}
