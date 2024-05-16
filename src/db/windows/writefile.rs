use bytes::Bytes;
use chrono::Utc;
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::vc::{winfile::WinFileEntry, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, vcerror::VCError};

pub fn write_file(db: &Database, file_name: String, buffer: Bytes, offset: usize) -> Result<usize, VCError> {
    let r = db.r_transaction()?;
    // working file already exists
    if let Some(mut working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        let mut working_new = working.clone();

        let WinFileEntry::File(mut bytes) = working_new.entry.1 else {
            return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
        };        

        working_new.stat.last_write_time = Utc::now();

        if offset + buffer.len() > bytes.len() {
            bytes.resize(offset + buffer.len(), 0)
        }
        bytes[offset..offset+buffer.len()].copy_from_slice(&buffer);        

        let rw = db.rw_transaction()?;
        rw.update(working, working_new)?;
        rw.commit()?;

        return Ok(buffer.len());
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}
