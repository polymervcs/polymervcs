use std::{collections::HashSet, fs, path::PathBuf, sync::OnceLock};

use serde::{Deserialize, Serialize};

use crate::{localconfig::root_dir, vcerror::VCError};

#[derive(Serialize, Deserialize)]
pub struct LocalConfig {
   pub workspaces: HashSet<PathBuf>,
   pub last_opened_workspace: Option<PathBuf>,
}

pub fn path() -> &'static PathBuf {
   static CONFIG_PATH: OnceLock<PathBuf> = OnceLock::new();
   CONFIG_PATH.get_or_init(|| root_dir().join("config.toml"))
}

pub fn read(config_path: &PathBuf) -> Result<LocalConfig, VCError> {
   let config_str = fs::read_to_string(config_path)?;
   Ok(toml::from_str::<LocalConfig>(&config_str)?)
}

pub fn write(config_path: &PathBuf, config: &LocalConfig) -> Result<(), VCError> {
   let config_str = toml::to_string_pretty(config).unwrap();
   Ok(fs::write(config_path, config_str)?)
}

pub fn ensure_exists(config_path: &PathBuf) -> Result<(), VCError> {
   if !config_path.try_exists()? {
      fs::create_dir_all(config_path.parent().unwrap())?;  
      write(
         config_path, 
         &LocalConfig{
            workspaces: HashSet::new(),
            last_opened_workspace: None,
         }
      )?;
  }
  Ok(())
}
