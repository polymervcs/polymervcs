use common::vcerror::VCError;
use native_db::Database;

use common::db::get_working_from_file_name;

pub fn set_file_attributes(db: &Database, file_name: String, file_attributes: u32) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? {

        let mut working_new = working.clone();
        working_new.stat.attributes = file_attributes;

        let rw = db.rw_transaction()?;
        rw.update( working, working_new)?;
        rw.commit()?;
    }
    
    Ok(())
}
