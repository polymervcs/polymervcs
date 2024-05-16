use chrono::Utc;
use native_db::Database;

use crate::{db::{is_root, vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, vcerror::VCError};

pub fn close_file(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        if is_root(&working) {
            return Ok(())
        }        
        
        let mut working_new = working.clone();
        let now = Utc::now();
        working_new.stat.last_access_time = now;
        working_new.stat.last_write_time = now;

        let rw = db.rw_transaction()?;
        rw.update( working, working_new)?;     
        rw.commit()?;
    }
    else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        if is_root(&committed) {
            return Ok(())
        }       
        
        let mut committed_new = committed.clone();
        let now = Utc::now();
        committed_new.stat.last_access_time = now;
        committed_new.stat.last_write_time = now;

        let rw = db.rw_transaction()?;
        rw.update( committed, committed_new)?;     
        rw.commit()?;
    }
    
    Ok(())
}
