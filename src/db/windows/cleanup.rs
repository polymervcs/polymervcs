use native_db::Database;

use crate::{db::vc::workingwinfile::{WorkingWinFile, WorkingWinFileKey}, vcerror::VCError};

pub fn clean_up(db: &Database, file_name: String, delete: bool) -> Result<(), VCError> {
    if !delete {
        return Ok(())
    }
    
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        let rw = db.rw_transaction()?;
        rw.remove(win_file)?;
        rw.commit()?;
    }

    Ok(())
}