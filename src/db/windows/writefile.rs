use std::time::SystemTime;

use bytes::Bytes;
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn write_file(db: &Database, file_name: String, buffer: Bytes, offset: usize) -> Result<usize, VCError> {
    let r = db.r_transaction()?;
    // working file already exists
    if let Some(mut win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        let win_file_old = win_file.clone();

        let entry = win_file.0.entry.clone();
        let mut bytes = match entry {
            WinFileEntry::File(bytes) => bytes,
            WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
        };        

        if offset + buffer.len() > bytes.len() {
            bytes.resize(offset + buffer.len(), 0)
        }

        bytes[offset..offset+buffer.len()].copy_from_slice(&buffer);

        win_file.0.entry = WinFileEntry::File(bytes);
        win_file.0.stat.last_write_time = SystemTime::now();

        let rw = db.rw_transaction()?;
        rw.update(win_file_old, win_file)?;
        rw.commit()?;

        return Ok(buffer.len());
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}
