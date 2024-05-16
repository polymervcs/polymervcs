use dokan::FindData;
use native_db::Database;
use widestring::U16CString;

use crate::{db::{children, vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, winfile::WinFileEntry, winfilestat::WinFileStat, workingwinfile::{WorkingType, WorkingWinFile, WorkingWinFileKey}}}, vcerror::VCError};

pub fn find_files(db: &Database, file_name: String) -> Result<Vec<FindData>, VCError> {
    let r = db.r_transaction()?;
    let mut find_data = Vec::new();

    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        for child in children(&r, &working, WorkingWinFileKey::get_secondary_key_hierarchy, &file_name[..])? {
            match &&child.entry.1 {
                WinFileEntry::File(bytes) => push(&mut find_data, &working.stat, bytes.len() as u64, &working.name),
                WinFileEntry::Directory => push(&mut find_data, &working.stat, 0u64, &working.name), //FIXME
            };
        }
    } else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        for child in children(&r, &committed, CommittedWinFileKey::get_secondary_key_hierarchy, &file_name[..])?  {
            match &child.entry {
                WinFileEntry::File(bytes) => push(&mut find_data, &committed.stat, bytes.len() as u64, &committed.name),
                WinFileEntry::Directory => push(&mut find_data, &committed.stat, 0u64, &committed.name), //FIXME
            };
        }
    }
    
    Ok(find_data)
}

fn push(find_data: &mut Vec<FindData>, stat: &WinFileStat, file_size: u64, name: &str) {
    find_data.push(FindData {
        attributes: stat.attributes,
        creation_time: stat.creation_time.into(),
        last_access_time: stat.last_access_time.into(),
        last_write_time: stat.last_write_time.into(),
        file_size,
        file_name: U16CString::from_str(name).unwrap(),
    });
}
