use std::{collections::{HashMap, HashSet}, fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json_any_key::*;
use url::Url;

use crate::{auth::session::Session, db::user::UserId, localconfig::root_dir, pvcserror::PVCSError};

use super::mergetool::MergeTool;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalConfig {
   pub workspaces: HashSet<PathBuf>,
   pub last_opened_workspace: Option<PathBuf>,

   #[serde(with = "any_key_map")]
   pub sessions: HashMap<UserId, Session>,
   pub servers: HashMap<UserId, HashSet<Url>>,
   pub last_session: Option<(Url, UserId, Session)>,

   pub merge_tool: Option<MergeTool>,
}

impl LocalConfig {
   pub fn path() -> PathBuf {
      root_dir().join("config.json")
   }

   pub fn read(config_path: &PathBuf) -> Result<Self, PVCSError> {
      Self::ensure_exists(config_path)?;
      let config_str = fs::read_to_string(config_path)?;
      Ok(serde_json::from_str::<Self>(&config_str)?)
   }
   
   pub fn write(&self, config_path: &PathBuf) -> Result<(), PVCSError> {
      fs::create_dir_all(config_path.parent().unwrap())?;
      let config_str = serde_json::to_string_pretty(self).unwrap();
      Ok(fs::write(config_path, config_str)?)
   }
   
   pub fn ensure_exists(config_path: &PathBuf) -> Result<(), PVCSError> {
      if !config_path.try_exists()? {
         LocalConfig{
            workspaces: HashSet::new(),
            last_opened_workspace: None,
            sessions: HashMap::new(),
            servers: HashMap::new(), 
            last_session: None,
            merge_tool: None,
         }.write(config_path)?;
      }
      Ok(())
   }

   pub fn get_session_access_token(&self, user_id: &UserId) -> Result<String, PVCSError> {
      match self.sessions.get(&user_id) {
        Some(session) => Ok(session.access_token.clone()),
        None => Err(PVCSError::SessionError),
      }
   }

   pub fn get_last_session_access_token(&self) -> Result<String, PVCSError> {
      match &self.last_session {
        Some(session) => Ok(session.2.access_token.clone()),
        None => Err(PVCSError::SessionError),
      }
   }
}