use chrono::Utc;
use common::vcerror::VCError;
use native_db::Database;

use common::db::{get_working_from_file_name, is_root};

pub fn close_file(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? {
        if is_root(db, &working.win_file_id)? {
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
    
    Ok(())
}
