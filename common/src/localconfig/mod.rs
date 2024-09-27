use std::path::PathBuf;

pub mod localconfig;
pub mod mergetool;
pub mod repotype;

fn root_dir() -> PathBuf {
    dirs::config_dir().unwrap().join("polymervcs")
 }