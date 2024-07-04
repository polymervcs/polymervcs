use native_db::Database;

use crate::vcerror::VCError;

pub fn create_defaults(_: &Database) -> Result<(), VCError> {
    Ok(())
}