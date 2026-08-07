use std::{collections::{HashMap, HashSet}, fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use serde_json_any_key::*;
use url::Url;

use crate::{auth::loginsession::LoginSession, db::user::UserId, localconfig::root_dir, pvcserror::PVCSError};

use super::mergetool::MergeTool;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SignInState {
   SignedIn(UserId, Option<Url>),
   ActiveWorkspace(UserId, Url, PathBuf)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocalConfig {
   pub workspaces: HashSet<PathBuf>,
   
   #[serde(with = "any_key_map")]
   pub sessions: HashMap<UserId, LoginSession>,
   pub servers: HashMap<UserId, HashSet<Url>>,
      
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
            servers: HashMap::new(),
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

   pub fn get_active_server(&self) -> Option<Url> {
      self.sign_in_state.as_ref().and_then(|s| match s {
         SignInState::SignedIn(_, repo_url) => repo_url.clone(),
         SignInState::ActiveWorkspace(_, repo_dir, _) => Some(repo_dir.clone()),
      })
   }

   pub fn get_active_workspace_dir(&self) -> Option<PathBuf> {
      self.sign_in_state.as_ref().and_then(|s| match s {
         SignInState::SignedIn(..) => None,
         SignInState::ActiveWorkspace(.., dir) => Some(dir.clone()),
      })
   }

   pub fn get_session_access_token(&self, user_id: &UserId) -> Result<String, PVCSError> {
      match self.sessions.get(&user_id) {
        Some(session) => Ok(session.access_token.clone()),
        None => Err(PVCSError::SessionError),
      }
   }

   pub fn get_active_session_access_token(&self) -> Result<String, PVCSError> {
      let Some(user_id) = &self.get_active_user_id() else {
         return Err(PVCSError::SessionError);
      };
      
      self.sessions.get(user_id)
         .and_then(|session| Some(session.access_token.clone()))
         .ok_or(PVCSError::SessionError)
   }

   pub fn get_servers(&self, user_id: &UserId) -> Vec<String> {
      let Some(servers) = self.servers.get(&user_id) else {
         return vec![]
      };
      
      servers.iter().map(|server| server.to_string()).collect()
   }

   pub fn has_server(&self, user_id: &UserId, url: &Url) -> bool{
      let Some(servers) = self.servers.get(&user_id) else { return false; };
      servers.contains(&url)
   }
}