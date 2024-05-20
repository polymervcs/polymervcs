use chrono::{DateTime, Utc};
use native_db::{transaction::RwTransaction, Database};
use winapi::{shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_INVALID_DEVICE_REQUEST, STATUS_OBJECT_NAME_COLLISION, STATUS_OBJECT_NAME_INVALID}, um::winnt::FILE_ATTRIBUTE_READONLY};

use crate::{db::{get_committed_from_file_name, get_committed_from_file_name_rw, get_working_from_file_name, get_working_from_file_name_rw, split_path, to_working, vc::{manytomany::workingancestries::{WorkingAncestries, WorkingAncestriesId}, winfile::WinFileEntry, winfilestat::WinFileStat, workingwinfile::WorkingWinFile}}, vcerror::VCError};

pub fn move_file(db: &Database, file_name: String, new_file_name: String, replace_if_existing: bool) -> Result<(), VCError> {
    // seems to be called individually by dokan for each child individually?
    // don't have to worry about moving children?

    let now = Utc::now();

    let r = db.r_transaction()?;
    
    let full = file_name.clone();
    if split_path(&file_name).is_none() {
        return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID));
    };
    
    let full_new = new_file_name.clone();
    if split_path(&new_file_name).is_none() {
        return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)) 
    };

    // get or premtively create dest working file 
    let (working_src, working_ancestry_src) = if let Some((working_src, working_ancestry_src)) = get_working_from_file_name(&r, &full[..])? {
        (working_src, working_ancestry_src)
    } else if let Some((committed, committed_ancestry)) = get_committed_from_file_name(&r, &full[..])? {
        let now = Utc::now();
        let working = to_working(&r, &committed, now)?;
        let working_ancestry = WorkingAncestries {
            working_ancestries_id: WorkingAncestriesId::new(now),
            parent_win_file_id: None,
            full_path: file_name.to_owned(),
            win_file_id: working.win_file_id.clone(),
        };
        (working, working_ancestry)
    } else {
        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    };

    // check if dest exists
    if let Some((working_dest, working_ancestry_dest)) = get_working_from_file_name(&r, &full_new[..])? {
        can_move(&working_dest.stat, &working_src.entry.0, &working_dest.entry.0, replace_if_existing)?;

        let rw = db.rw_transaction()?;
        
        rw.remove(working_src.clone())?;
        rw.remove(working_ancestry_src.clone())?;
        rw.update(working_dest, working_src)?;
        rw.update(working_ancestry_dest.clone(), WorkingAncestries {
            working_ancestries_id: working_ancestry_src.working_ancestries_id,
            parent_win_file_id: working_ancestry_dest.parent_win_file_id,
            full_path: full_new.to_owned(),
            win_file_id: working_ancestry_src.win_file_id,
        })?;

        rw.commit()?;
    
    } else if let Some((committed_src, _)) = get_committed_from_file_name(&r, &full_new[..])? {
        can_move(&committed_src.stat, &working_src.entry.0, &committed_src.entry, replace_if_existing)?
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
        _ => Ok(())
    }    
}
