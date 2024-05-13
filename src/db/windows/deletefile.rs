use native_db::Database;

use crate::{db::vc::{iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, vcerror::VCError};

pub fn delete_file(db: &Database, file_name: String) -> Result<bool, VCError> {
    let r = db.r_transaction()?;

    let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? else {
        return Ok(false);
    };

    let mut win_file_new = win_file.clone();
    win_file_new.win_file_mut().stat.pending_delete = true;

    let rw = db.rw_transaction()?;
    rw.update(win_file, win_file_new)?;
    rw.commit()?;
    
    Ok(true)
}
