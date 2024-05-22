use common::vcerror::VCError;
use native_db::Database;

use common::db::{get_committed_from_file_name, get_working_from_file_name};

pub fn delete_file(db: &Database, file_name: String) -> Result<bool, VCError> {
    let r = db.r_transaction()?;

    let can_delete = if let Some(_) = get_working_from_file_name(&r, &file_name[..])? {
        true
    } else if let Some(_) = get_committed_from_file_name(&r, &file_name[..])? {
        true
    } else {
        false
    };
    
    Ok(can_delete)
}