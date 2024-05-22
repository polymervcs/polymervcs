use chrono::Utc;
use common::vcerror::VCError;
use native_db::Database;

use common::db::get_committed_from_file_name;

pub fn set_file_time(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some((working, _)) = get_committed_from_file_name(&r, & file_name[..])? {

        let mut working_new = working.clone();
        working_new.stat.last_access_time = Utc::now();

        let rw = db.rw_transaction()?;
        rw.update( working, working_new)?;
        rw.commit()?;
    }
    
    Ok(())
}