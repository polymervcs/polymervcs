use chrono::Utc;
use native_db::Database;
use winapi::shared::ntstatus::STATUS_FILE_INVALID;

use crate::{db::vc::{iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, dbfs::windows::securitydescriptor::SecurityDescriptor, vcerror::VCError};

pub fn set_file_security(db: &Database, file_name: String, _security_information: u32, security_descriptor: SecurityDescriptor,) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    
    let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };

    let mut working_new = working.clone();
    working_new.win_file_mut().stat.last_access_time = Utc::now();
    working_new.win_file_mut().stat.security_descriptor = security_descriptor.to_str();

    let rw = db.rw_transaction()?;
    rw.update(working, working_new)?;
    rw.commit()?;    
    Ok(())
}
