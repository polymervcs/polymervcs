use std::time::SystemTime;

use native_db::Database;

use crate::{db::vc::workingwinfile::{WorkingWinFile, WorkingWinFileKey}, vcerror::VCError};

pub fn close_file(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        if &win_file.0.name == "\\" && &win_file.0.hierarchy == "" {
            return Ok(())
        }        
        
        let mut win_file_new = win_file.clone();
        let now = SystemTime::now();
        win_file_new.0.stat.last_access_time = now;
        win_file_new.0.stat.last_write_time = now;

        let rw = db.rw_transaction()?;
        rw.update( win_file, win_file_new)?;     
        rw.commit()?;
    }
    
    Ok(())
}
