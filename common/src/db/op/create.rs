use std::env;

use native_db::DatabaseBuilder;

use crate::{db::op::open::open, vcerror::VCError};

pub fn create(name: &str) -> Result<(), VCError> {
    let full_path = env::current_dir()?.join(name).join("vc.db");
    if full_path.try_exists()? {
        return Err(VCError::CommitError(format!("A version control repo already seems to exist at {}", &name)));
    }

    let mut builder = DatabaseBuilder::new();
    let _db = open(&full_path, &mut builder)?;
    Ok(())
}