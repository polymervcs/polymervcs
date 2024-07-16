use native_db::Database;

use crate::pvcserror::PVCSError;

pub fn create_defaults(_: &Database) -> Result<(), PVCSError> {
    Ok(())
}