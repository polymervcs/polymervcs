use std::path::PathBuf;

mod command;
pub mod difftool;
#[allow(clippy::module_inception)]
pub mod localconfig;
pub mod mergetool;

fn root_dir() -> PathBuf {
    dirs::home_dir().unwrap().join(crate::PVCS_ROOT_DIR)
 }