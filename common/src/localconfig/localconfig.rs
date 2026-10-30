use std::{collections::HashMap, fs, path::PathBuf};

use anyhow::Context;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json_any_key::*;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, localconfig::root_dir};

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
   // hotswap-config lowercases these keys, which is fine since `ServerUrl`s compare
   // case-insensitively.
   #[serde(default, with = "any_key_map")]
   pub sessions: HashMap<ServerUrl, LoginSession>,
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
               Ok(()) => warn!("Moved unreadable local config to {}", backup_path.display()),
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
      Ok(fs::write(config_path, config_str)?)
   }

   pub fn ensure_exists(config_path: &PathBuf) -> Result<(), anyhow::Error> {
      if !config_path.try_exists()? {
         LocalConfig::default().write(config_path)?;
      }
      Ok(())
   }
}