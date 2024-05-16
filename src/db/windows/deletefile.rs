use native_db::Database;

use crate::{db::vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, vcerror::VCError};

pub fn delete_file(db: &Database, file_name: String) -> Result<bool, VCError> {
    let r = db.r_transaction()?;

    let can_delete = if let Some(_) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        true
    } else if let Some(_) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        true
    } else {
        false
    };
    
    Ok(can_delete)
}