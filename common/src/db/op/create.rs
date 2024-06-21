use std::path::PathBuf;

use native_db::DatabaseBuilder;

use crate::{localconfig::localconfig, vcerror::VCError};

use super::open::open;

pub fn create(name: &str, dir: &PathBuf) -> Result<(), VCError> {
    let dir = dir.join(name);
    let full_path = dir.join("vc.db");
    if full_path.try_exists()? {
        return Err(VCError::CommitError(format!("A version control repo already seems to exist at {}", &name)));
    }

    let mut builder = DatabaseBuilder::new();
    let _db = open(&full_path, &mut builder)?;

    localconfig::ensure_exists(localconfig::path())?;
    let mut config = localconfig::read(&localconfig::path())?;
    config.workspaces.insert(dir);
    localconfig::write(&localconfig::path(), &config)?;

    Ok(())
}