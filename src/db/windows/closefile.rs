use chrono::Utc;
use native_db::Database;

use crate::{db::vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, vcerror::VCError};

pub fn close_file(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        if &working.win_file().name == "\\" && &working.win_file().hierarchy == "" {
            return Ok(())
        }        
        
        let mut working_new = working.clone();
        let now = Utc::now();
        working_new.win_file_mut().stat.last_access_time = now;
        working_new.win_file_mut().stat.last_write_time = now;

        let rw = db.rw_transaction()?;
        rw.update( working, working_new)?;     
        rw.commit()?;
    }
    else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        if &committed.win_file().name == "\\" && &committed.win_file().hierarchy == "" {
            return Ok(())
        }        
        
        let mut committed_new = committed.clone();
        let now = Utc::now();
        committed_new.win_file_mut().stat.last_access_time = now;
        committed_new.win_file_mut().stat.last_write_time = now;

        let rw = db.rw_transaction()?;
        rw.update( committed, committed_new)?;     
        rw.commit()?;
    }
    
    Ok(())
}
