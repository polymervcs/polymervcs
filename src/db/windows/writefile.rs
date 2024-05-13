use bytes::Bytes;
use chrono::Utc;
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::vc::{iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, vcerror::VCError};

use super::winfile::WinFileEntry;

pub fn write_file(db: &Database, file_name: String, buffer: Bytes, offset: usize) -> Result<usize, VCError> {
    let r = db.r_transaction()?;
    // working file already exists
    if let Some(mut working_new) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        let working = working_new.clone();

        let entry = working_new.win_file().entry.clone();
        let WinFileEntry::File(mut bytes) = entry else {
            return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
        };        

        if offset + buffer.len() > bytes.len() {
            bytes.resize(offset + buffer.len(), 0)
        }

        bytes[offset..offset+buffer.len()].copy_from_slice(&buffer);

        working_new.win_file_mut().entry = WinFileEntry::File(bytes);
        working_new.win_file_mut().stat.last_write_time = Utc::now();

        let rw = db.rw_transaction()?;
        rw.update(working, working_new)?;
        rw.commit()?;

        return Ok(buffer.len());
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}
