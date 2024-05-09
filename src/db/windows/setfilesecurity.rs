use std::time::SystemTime;

use native_db::Database;
use winapi::shared::ntstatus::STATUS_FILE_INVALID;

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn set_file_security(db: &Database, file_name: String, _security_information: u32, security_descriptor: SecurityDescriptor,) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    
    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };

    let mut new_win_file = win_file.clone();
    new_win_file.0.stat.last_access_time = SystemTime::now();
    new_win_file.0.stat.security_descriptor = security_descriptor.to_str();

    let rw = db.rw_transaction()?;
    rw.update(win_file, new_win_file)?;
    rw.commit()?;    
    Ok(())
}
