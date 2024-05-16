use chrono::Utc;
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::vc::{winfile::WinFileEntry, workingwinfile::{WorkingWinFile, WorkingWinFileEntry, WorkingWinFileKey}}, vcerror::VCError};

pub fn set_end_of_file(db: &Database, file_name: String, offset: i64) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? else {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    };

    match &working.entry.1 {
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
                name: working.name.clone(),
                hierarchy: working.hierarchy.clone(),
                stat,
                entry: WorkingWinFileEntry(working.entry.0, WinFileEntry::File(bytes)),
            };

            let rw = db.rw_transaction()?;
            rw.update(working, working_new)?;
            rw.commit()?; 

            Ok(())
        },
        WinFileEntry::Directory => Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    }  
}
