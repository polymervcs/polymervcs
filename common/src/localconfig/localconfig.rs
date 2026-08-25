use std::{collections::{HashMap, HashSet}, fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json_any_key::*;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, localconfig::root_dir};

use super::mergetool::MergeTool;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum GuiState {
   #[default]
   SignedOut,
   SignedIn(ServerUrl, GuiView),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum GuiView {
   #[default]
   Home,
   Workspace(PathBuf)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LocalConfig {
   #[serde(with = "any_key_map")]
   pub sessions: HashMap<ServerUrl, LoginSession>,
   pub workspaces: HashSet<PathBuf>,
      
   pub gui_state: GuiState,
   pub merge_tool: Option<MergeTool>,
}

impl LocalConfig {
   pub fn path() -> PathBuf {
      root_dir().join("config.json")
   }

   pub fn read(config_path: &PathBuf) -> Result<Self, anyhow::Error> {
      Self::ensure_exists(config_path)?;
      let config_str = fs::read_to_string(config_path)?;
      Ok(serde_json::from_str::<Self>(&config_str)?)
   }
   
   pub fn write(&self, config_path: &PathBuf) -> Result<(), anyhow::Error> {
      fs::create_dir_all(config_path.parent().unwrap())?;
      let config_str = serde_json::to_string_pretty(self).unwrap();
      Ok(fs::write(config_path, config_str)?)
   }
   
   pub fn ensure_exists(config_path: &PathBuf) -> Result<(), anyhow::Error> {
      if !config_path.try_exists()? {
         LocalConfig::default().write(config_path)?;
      }
      Ok(())
   }

   pub fn get_session_access_token(&self, server_url: &ServerUrl) -> Result<String, anyhow::Error> {
      match self.sessions.get(&server_url) {
        Some(session) => Ok(session.access_token.clone()),
        None => Err(anyhow::anyhow!("No active session for {}", server_url.server_url)),
      }
   }
}