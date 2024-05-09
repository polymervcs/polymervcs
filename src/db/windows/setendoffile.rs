use std::time::SystemTime;

use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn set_end_of_file(db: &Database, file_name: String, offset: i64) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let mut win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    };
    let win_file_old = win_file.clone();

    let mut bytes = match win_file.0.entry.clone() {
        WinFileEntry::File(bytes) => bytes,
        WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    };

    let new_len = (bytes.len() as i64) + offset;
    bytes.resize(new_len as usize, 0u8);
    
    win_file.0.entry = WinFileEntry::File(bytes);
    win_file.0.stat.last_access_time = SystemTime::now();
    win_file.0.stat.last_write_time = SystemTime::now();

    let rw = db.rw_transaction()?;
    rw.update(win_file_old, win_file)?;
    rw.commit()?;   

    Ok(())   
}
