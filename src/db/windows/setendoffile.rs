use chrono::Utc;
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::vc::{iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, vcerror::VCError};

use super::winfile::{WinFile, WinFileEntry};

pub fn set_end_of_file(db: &Database, file_name: String, offset: i64) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? else {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    };

    match &working.win_file().entry {
        WinFileEntry::File(bytes) => {
            let mut bytes = bytes.clone();
            let new_len = (bytes.len() as i64) + offset;
            bytes.resize(new_len as usize, 0u8);

            let mut stat = working.win_file().stat.clone();
            let now = Utc::now();
            stat.last_access_time = now;
            stat.last_write_time = now;

            let working_new = WorkingWinFile::new(WinFile {
                win_file_id: working.win_file().win_file_id,
                name: working.win_file().name.clone(),
                hierarchy: working.win_file().hierarchy.clone(),
                stat,
                entry: WinFileEntry::File(bytes),
            });

            let rw = db.rw_transaction()?;
            rw.update(working, working_new)?;
            rw.commit()?;   

            Ok(())
        },
        WinFileEntry::Directory(_) => Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    }  
}
