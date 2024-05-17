use chrono::{DateTime, Utc};
use native_db::{transaction::{RTransaction, RwTransaction}, Database};
use winapi::{shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST, STATUS_OBJECT_NAME_COLLISION, STATUS_OBJECT_NAME_INVALID}, um::winnt::FILE_ATTRIBUTE_READONLY};

use crate::{db::{children, split_path, to_working, vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, winfile::WinFileEntry, winfilestat::WinFileStat, workingwinfile::{WorkingType, WorkingWinFile, WorkingWinFileKey}}}, vcerror::VCError};

pub fn move_file(db: &Database, file_name: String, new_file_name: String, replace_if_existing: bool) -> Result<(), VCError> {
    
    let now = Utc::now();

    let rw = db.rw_transaction()?;
    move_win_file(&db.r_transaction()?, &rw, now, file_name, new_file_name, replace_if_existing)?;
    rw.commit()?;

    Ok(())
}

fn move_win_file(r: &RTransaction, rw: &RwTransaction, now: DateTime<Utc>, file_name: String, new_file_name: String, replace_if_existing: bool) -> Result<(), VCError> {
    let full = file_name.clone();
    let Some((hierarchy, _name)) = split_path(&file_name) else {
        return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID));
    };
    
    let full_new = new_file_name.clone();
    let Some((hierarchy_new, name_new)) = split_path(&new_file_name) else {
        return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)) 
    };    
    
    // create dest working file
    let (working_src, from_committed) = if let Some(working_src) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full[..])? {
        if let WorkingType::Delete = working_src.entry.0 {
            return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
        }
        (working_src, false)
    } else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &full[..])? {
        (to_working(&committed, WorkingType::Move, r)?, true)
    } else {
        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    };

    // check if dest exists
    if let Some(working_dest) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full_new[..])? {
        can_move(&working_dest.stat, &working_src.entry.1, &working_dest.entry.1, replace_if_existing)?
    } else if let Some(committed_src) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &full_new[..])? {
        can_move(&committed_src.stat, &working_src.entry.1, &committed_src.entry, replace_if_existing)?
    }

    // move dir and all children
    if let WinFileEntry::Directory = &working_src.entry.1 {
        let children = children(r, &working_src, WorkingWinFileKey::get_secondary_key_hierarchy, &file_name[..])?; 
        for child in children {
            move_win_file(r, rw, now, format!("{}\\{}", &full, &child.name), format!("{}\\{}", &full_new, &child.name), replace_if_existing)?
        }
    }
    
    let mut working_dest = working_src.clone();
    working_dest.name = name_new.to_owned();
    working_dest.hierarchy = working_src.hierarchy.replacen(hierarchy, hierarchy_new, 1);

    if from_committed {
        rw.insert( working_dest)?;
    } else {
        rw.update(working_src, working_dest)?;
    }
    
    Ok(())
}


fn can_move<T, U>(stat: &WinFileStat, entry_src: &WinFileEntry<T>, entry_dst: &WinFileEntry<U>, replace_if_existing: bool) -> Result<(), VCError>{
    if !replace_if_existing {
        return Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION));
    }
    
    if stat.attributes & FILE_ATTRIBUTE_READONLY > 0 {
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    }

    // can't move or rename a file to an already existing directory and vice versa
    match (entry_src, entry_dst) {
        (WinFileEntry::File(_), WinFileEntry::Directory) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
        (WinFileEntry::Directory, WinFileEntry::File(_)) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
        _ => ()
    }

    Ok(())
}
