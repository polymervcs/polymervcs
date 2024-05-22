use bytes::Bytes;
use chrono::Utc;
use common::{db::{winfile::WinFileEntry, workingwinfile::{WorkingWinFile, WorkingWinFileEntry}}, vcerror::VCError};
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use common::db::get_working_from_file_name;

pub fn write_file(db: &Database, file_name: String, buffer: Bytes, offset: usize) -> Result<usize, VCError> {
    let r = db.r_transaction()?;
    // working file already exists
    let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? else {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    };

    match &working.entry.0 {
        WinFileEntry::File(bytes) => {
            let mut bytes = bytes.clone();

            if offset + buffer.len() > bytes.len() {
                bytes.resize(offset + buffer.len(), 0)
            }
            bytes[offset..offset+buffer.len()].copy_from_slice(&buffer);        

            let now = Utc::now();
            let mut stat = working.stat.clone();
            stat.last_access_time = now;
            stat.last_write_time = now;

            let working_new = WorkingWinFile {
                win_file_id: working.win_file_id,
                stat,
                entry: WorkingWinFileEntry(WinFileEntry::File(bytes)),
            };

            let rw = db.rw_transaction()?;
            rw.update(working, working_new)?;
            rw.commit()?;

            Ok(buffer.len())
        },
        WinFileEntry::Directory => Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    }
}
