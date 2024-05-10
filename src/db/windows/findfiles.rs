use dokan::FindData;
use native_db::Database;
use widestring::U16CString;

use crate::{db::vc::workingwinfile::{WorkingWinFile, WorkingWinFileKey}, vcerror::VCError};

use super::winfile::WinFileEntry;

pub fn find_files(db: &Database, file_name: String) -> Result<Vec<FindData>, VCError> {
    let r = db.r_transaction()?;
    let mut find_data = Vec::new();

    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        win_file
    } else {
        return Ok(find_data);
    };

    let children = r.scan().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_hierarchy)?
            .start_with(win_file.0.hierarchy)
            .filter(|w| w.0.hierarchy == file_name)
            .collect::<Vec<_>>();    

    for child in children {
        let (is_directory, file_size) = match child.0.entry {
            WinFileEntry::File(bytes) => (false, bytes.len() as u64),
            WinFileEntry::Directory(_) => (true, 0u64),
        };

        find_data.push(FindData {
            attributes: child.0.stat.attributes.get_output(is_directory),
            creation_time: child.0.stat.creation_time.into(),
            last_access_time: child.0.stat.last_access_time.into(),
            last_write_time: child.0.stat.last_write_time.into(),
            file_size: file_size,
            file_name: U16CString::from_str(child.0.name).unwrap(),
        });
    }
    
    Ok(find_data)
}
