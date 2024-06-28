use std::path::PathBuf;

pub mod cookiestore;
pub mod localconfig;

fn root_dir() -> PathBuf {
    dirs::config_dir().unwrap().join("version-control")
 }