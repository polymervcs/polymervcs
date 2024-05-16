use bytes::BytesMut;
use chrono::Utc;
use native_db::Database;

use crate::{db::vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, winfile::{WinFileEntry, WinFileId}, workingwinfile::{WorkingType, WorkingWinFile, WorkingWinFileEntry, WorkingWinFileKey}}, vcerror::VCError};

pub fn clean_up(db: &Database, file_name: String, delete: bool) -> Result<(), VCError> {
    if !delete { return Ok(()) }
    
    let r = db.r_transaction()?;
    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        let mut working_new = working.clone();
        working_new.entry = WorkingWinFileEntry(WorkingType::Delete, working.entry.1);
        
        let rw = db.rw_transaction()?;
        rw.update(working, working_new);
        rw.commit()?;
    } else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, file_name)? {
        let now = Utc::now();
        let entry = match committed.entry {
            WinFileEntry::File(_) => WinFileEntry::File(BytesMut::new()),
            WinFileEntry::Directory => WinFileEntry::Directory,
        };

        let rw = db.rw_transaction()?;
        rw.insert(WorkingWinFile {
            win_file_id: WinFileId::new(now),
            name: committed.name,
            hierarchy: committed.hierarchy,
            stat: committed.stat,
            entry: WorkingWinFileEntry(WorkingType::Delete, entry),
        })?;
        rw.commit()?;
    }

    Ok(())
}