use std::{collections::HashSet, fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{localconfig::root_dir, pvcserror::PVCSError};

use super::{mergetool::MergeTool, serverconnection::ServerConnection};

#[derive(Serialize, Deserialize)]
pub struct LocalConfig {
   pub workspaces: HashSet<PathBuf>,
   pub last_opened_workspace: Option<PathBuf>,

   pub server_connections: HashSet<ServerConnection>,
   pub last_server_connection: Option<ServerConnection>,

   pub merge_tool: Option<MergeTool>,
}

pub fn path() -> PathBuf {
   root_dir().join("config.toml")
}

pub fn read(config_path: &PathBuf) -> Result<LocalConfig, PVCSError> {
   ensure_exists(config_path)?;
   let config_str = fs::read_to_string(config_path)?;
   Ok(toml::from_str::<LocalConfig>(&config_str)?)
}

pub fn write(config_path: &PathBuf, config: &LocalConfig) -> Result<(), PVCSError> {
   fs::create_dir_all(config_path.parent().unwrap())?;  
   let config_str = toml::to_string_pretty(config).unwrap();
   Ok(fs::write(config_path, config_str)?)
}

pub fn ensure_exists(config_path: &PathBuf) -> Result<(), PVCSError> {
   if !config_path.try_exists()? {
      write(
         config_path,
         &LocalConfig{
            workspaces: HashSet::new(),
            last_opened_workspace: None,
            server_connections: HashSet::new(),
            last_server_connection: None,
            merge_tool: None, 
         }
      )?;
   }
   Ok(())
}