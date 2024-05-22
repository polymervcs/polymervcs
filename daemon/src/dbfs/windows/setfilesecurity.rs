use chrono::Utc;
use common::{dbfs::windows::securitydescriptor::SecurityDescriptor, vcerror::VCError};
use native_db::Database;
use winapi::shared::ntstatus::STATUS_FILE_INVALID;

use common::db::get_working_from_file_name;

pub fn set_file_security(db: &Database, file_name: String, _security_information: u32, security_descriptor: SecurityDescriptor,) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    
    let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };

    let mut working_new = working.clone();
    working_new.stat.last_access_time = Utc::now();
    working_new.stat.security_descriptor = security_descriptor.to_str();

    let rw = db.rw_transaction()?;
    rw.update(working, working_new)?;
    rw.commit()?;    
    Ok(())
}
