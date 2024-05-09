use native_db::Database;

use crate::{db::working::{WorkingWinFile, WorkingWinFileKey}, vcerror::VCError};

pub (crate) fn cleanup(db: &Database, file_name: String, delete: bool) -> Result<(), VCError> {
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