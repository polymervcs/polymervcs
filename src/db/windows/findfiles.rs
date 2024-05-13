use dokan::FindData;
use native_db::Database;
use widestring::U16CString;

use crate::{db::{children, vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, vcerror::VCError};

use super::winfile::WinFileEntry;

pub fn find_files(db: &Database, file_name: String) -> Result<Vec<FindData>, VCError> {
    let r = db.r_transaction()?;
    let mut find_data = Vec::new();

    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        for child in children(&r, &working, WorkingWinFileKey::get_secondary_key_hierarchy, &file_name[..])? {
            let (is_directory, file_size) = match &child.win_file().entry {
                WinFileEntry::File(bytes) => (false, bytes.len() as u64),
                WinFileEntry::Directory(_) => (true, 0u64),
            };

            find_data.push(FindData {
                attributes: child.win_file().stat.attributes.get_output(is_directory),
                creation_time: child.win_file().stat.creation_time.into(),
                last_access_time: child.win_file().stat.last_access_time.into(),
                last_write_time: child.win_file().stat.last_write_time.into(),
                file_size: file_size,
                file_name: U16CString::from_str(&child.win_file().name).unwrap(),
            });
        }
    } else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        for child in children(&r, &committed, CommittedWinFileKey::get_secondary_key_hierarchy, &file_name[..])?  {
            let (is_directory, file_size) = match &child.win_file().entry {
                WinFileEntry::File(bytes) => (false, bytes.len() as u64),
                WinFileEntry::Directory(_) => (true, 0u64),
            };

            find_data.push(FindData {
                attributes: child.win_file().stat.attributes.get_output(is_directory),
                creation_time: child.win_file().stat.creation_time.into(),
                last_access_time: child.win_file().stat.last_access_time.into(),
                last_write_time: child.win_file().stat.last_write_time.into(),
                file_size: file_size,
                file_name: U16CString::from_str(&child.win_file().name).unwrap(),
            });
        }
    }
    
    Ok(find_data)
}
