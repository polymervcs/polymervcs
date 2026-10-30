use std::path::PathBuf;

pub mod difftool;
pub mod localconfig;
pub mod mergetool;

fn root_dir() -> PathBuf {
    dirs::config_dir().unwrap().join("polymervcs")
 }