use chrono::Utc;
use common::{db::{winfile::WinFileEntry, workingwinfile::{WorkingWinFile, WorkingWinFileEntry}}, vcerror::VCError};
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use common::db::get_working_from_file_name;

pub fn set_end_of_file(db: &Database, file_name: String, offset: i64) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? else {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    };

    match &working.entry.0 {
        WinFileEntry::File(bytes) => {
            let mut bytes = bytes.clone();
            let new_len = (bytes.len() as i64) + offset;
            bytes.resize(new_len as usize, 0u8);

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

            Ok(())
        },
        WinFileEntry::Directory => Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    }  
}
