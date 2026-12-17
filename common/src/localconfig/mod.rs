use std::path::PathBuf;

mod command;
pub mod difftool;
#[allow(clippy::module_inception)]
pub mod localconfig;
pub mod mergetool;

#[expect(clippy::expect_used, reason = "the local config is kept in the home folder, so the client can't work without one")]
fn root_dir() -> PathBuf {
    dirs::home_dir().expect("Failed to find the home folder for the local config").join(crate::PVCS_ROOT_DIR)
 }