use std::{collections::{HashMap, HashSet}, fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json_any_key::*;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, db::user::UserId, localconfig::root_dir, pvcserror::PVCSError};

use super::mergetool::MergeTool;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SignInState {
   SignedIn(UserId, ServerUrl),
   ActiveWorkspace(UserId, ServerUrl, PathBuf)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocalConfig {
   #[serde(with = "any_key_map")]
   pub sessions: HashMap<ServerUrl, LoginSession>,
   pub workspaces: HashSet<PathBuf>,
      
   pub sign_in_state: Option<SignInState>,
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
            sessions: HashMap::new(),
            sign_in_state: None, 
            merge_tool: None,
         }.write(config_path)?;
      }
      Ok(())
   }

   pub fn get_active_user_id(&self) -> Option<UserId> {
      self.sign_in_state.as_ref().and_then(|s| match s {
         SignInState::SignedIn(user_id, _) => Some(user_id.clone()),
         SignInState::ActiveWorkspace(user_id, _, _) => Some(user_id.clone()),
      })
   }

   pub fn get_session_access_token(&self, server_url: &ServerUrl) -> Result<String, PVCSError> {
      match self.sessions.get(&server_url) {
        Some(session) => Ok(session.access_token.clone()),
        None => Err(PVCSError::SessionError),
      }
   }
}