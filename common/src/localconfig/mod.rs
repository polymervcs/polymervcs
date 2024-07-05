use std::path::PathBuf;

pub mod cookiestore;
pub mod localconfig;
pub mod serverconnection;

fn root_dir() -> PathBuf {
    dirs::config_dir().unwrap().join("version-control")
 }