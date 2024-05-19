use dokan::FindData;
use native_db::Database;
use widestring::U16CString;

use crate::{db::{get_committed_from_file_name, get_working_from_file_name, vc::{committedwinfile::CommittedWinFile, manytomany::workingancestries::{WorkingAncestries, WorkingAncestriesKey}, winfile::WinFileEntry, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile}}}, vcerror::VCError};

pub fn find_files(db: &Database, file_name: String) -> Result<Vec<FindData>, VCError> {
   
    let mut find_data = Vec::new();

    if let (Some(_), Some(working_ancestry)) = get_working_from_file_name(db, &file_name[..])? {
        let r = db.r_transaction()?;
        for child in r.scan().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_parent_win_file_id)?.start_with(working_ancestry.parent_win_file_id.as_key()) {
            if let Some(working) = r.get().primary::<WorkingWinFile>(child.win_file_id)? {
                find_working(&mut find_data, &working);
            } else if let Some(committed) = r.get().primary::<CommittedWinFile>(child.win_file_id)? {
                find_committed(&mut find_data, &committed);
            }
        }
    } else if let (Some(committed), Some(_)) = get_committed_from_file_name(db, &file_name[..])? {
        find_committed(&mut find_data, &committed);
    }
    
    Ok(find_data)
}

fn find_working(find_data: &mut Vec<FindData>, working: &WorkingWinFile) {
    match &working.entry {
        WinFileEntry::File(bytes) => push(&mut find_data, &working.stat, bytes.len() as u64, &working.name),
        WinFileEntry::Directory => push(&mut find_data, &working.stat, 0u64, &working.name), //FIXME
    };
}

fn find_committed(find_data: &mut Vec<FindData>, committed: &CommittedWinFile) {
    match &committed.entry {
        WinFileEntry::File(bytes) => push(&mut find_data, &committed.stat, bytes.len() as u64, &committed.name),
        WinFileEntry::Directory => push(&mut find_data, &committed.stat, 0u64, &committed.name), //FIXME
    };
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
