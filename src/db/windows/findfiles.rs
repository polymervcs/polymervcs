use dokan::FindData;
use native_db::Database;
use widestring::U16CString;

use crate::{db::{file_name, get_committed, get_committed_from_file_name, get_working, get_working_from_file_name, vc::{committedwinfile::CommittedWinFile, manytomany::{ancestries::Ancestries, workingancestries::{WorkingAncestries, WorkingAncestriesKey}}, winfile::WinFileEntry, winfilestat::WinFileStat, workingwinfile::WorkingWinFile}}, vcerror::VCError};

pub fn find_files(db: &Database, file_name: String) -> Result<Vec<FindData>, VCError> {
    let mut find_data = Vec::new();

    if file_name.len() <= 0 {
        return Ok(find_data)
    }
    
    let r = db.r_transaction()?;
    if let Some((_, working_ancestry)) = get_working_from_file_name(&r, &file_name[..])? {
        let children = r.scan().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_parent_win_file_id)?
            .start_with(working_ancestry.get_parent_win_file_id().0)
            .filter(|c| c.full_path != &file_name[..])
            .collect::<Vec<_>>();
        
        for child in children {
            if let Some((working, working_ancestries)) = get_working(&r, &child.win_file_id)? {
                find_working(&mut find_data, &working, &working_ancestries);
            } else if let Some((committed, committed_ancestry)) = get_committed(&r, &child.win_file_id)? {
                find_committed(&mut find_data, &committed, &committed_ancestry);
            }
        }
    } else if let Some((committed, committed_ancrestry)) = get_committed_from_file_name(&r, &file_name[..])? {
        find_committed(&mut find_data, &committed, &committed_ancrestry);
    }
    
    Ok(find_data)
}

fn find_working(find_data: &mut Vec<FindData>, working: &WorkingWinFile, working_ancestry: &WorkingAncestries) {
    match &working.entry.0 {
        WinFileEntry::File(bytes) => push(find_data, &working.stat, bytes.len() as u64, file_name(&working_ancestry.full_path)),
        WinFileEntry::Directory => push(find_data, &working.stat, 0u64, file_name(&working_ancestry.full_path)), //FIXME
    };
}

fn find_committed(find_data: &mut Vec<FindData>, committed: &CommittedWinFile, committed_ancestry: &Ancestries) {
    match &committed.entry {
        WinFileEntry::File(bytes) => push(find_data, &committed.stat, bytes.len() as u64, file_name(&committed_ancestry.full_path)),
        WinFileEntry::Directory => push(find_data, &committed.stat, 0u64, file_name(&committed_ancestry.full_path)), //FIXME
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
