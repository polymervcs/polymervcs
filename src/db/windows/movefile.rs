use native_db::{transaction::RwTransaction, Database};
use winapi::{shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_FILE_INVALID, STATUS_OBJECT_NAME_COLLISION, STATUS_OBJECT_NAME_INVALID}, um::winnt::FILE_ATTRIBUTE_READONLY};

use crate::{db::{split_path, vc::{iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, vcerror::VCError};

use super::winfile::WinFileEntry;

pub fn move_file(db: &Database, file_name: String, new_file_name: String, replace_if_existing: bool) -> Result<(), VCError> {
    let full = file_name.clone();

    let Some((hierarchy, name)) = split_path(&file_name) else {
        return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID));
    };
    
    let r = db.r_transaction()?;

    let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full[..])? else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };    

    let full_new = new_file_name.clone();
    let Some((hierarchy_new, name_new)) = split_path(&new_file_name) else {
        return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)) 
    }; 

    // check if dest exists
    if let Some(existing_win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full_new[..])? {
        if !replace_if_existing {
            return Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION));
        }
        
        if &existing_win_file.win_file().stat.attributes.value & FILE_ATTRIBUTE_READONLY > 0 {
            return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
        }

        // can't move or rename a file to an already existing directory and vice versa
        match (&working.win_file().entry, &existing_win_file.win_file().entry) {
            (WinFileEntry::Directory(_), WinFileEntry::File(_)) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
            (WinFileEntry::Directory(_), WinFileEntry::Directory(_)) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
            _ => ()
        }
    }    

    // move dir and all children
    let rw = db.rw_transaction()?;
    if let WinFileEntry::Directory(_) = &working.win_file().entry {
        let children = r.scan().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_hierarchy)?
            .start_with(&working.win_file().hierarchy[..])
            .filter(|w| w.win_file().hierarchy == &name[..])
            .collect::<Vec<_>>();
        
        for child in children {
            move_win_file(&rw, child, name_new, hierarchy, hierarchy_new)?
        }
    } 
    move_win_file(&rw, working, name_new, hierarchy, hierarchy_new)?;
    rw.commit()?;

    Ok(())
}

fn move_win_file(rw: &RwTransaction, win_file: WorkingWinFile, name_new: &str, hierarchy: &str, hierarchy_new: &str) -> Result<(), VCError> {
    let mut win_file_new = win_file.clone();
    win_file_new.win_file_mut().hierarchy = win_file_new.win_file().hierarchy.replacen(hierarchy, hierarchy_new, 1);
    win_file_new.win_file_mut().name = name_new.to_owned();
    Ok(rw.update(win_file, win_file_new)?)
}