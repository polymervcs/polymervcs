use native_db::{transaction::RwTransaction, Database};
use winapi::{shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_FILE_INVALID, STATUS_OBJECT_NAME_COLLISION, STATUS_OBJECT_NAME_INVALID}, um::winnt::FILE_ATTRIBUTE_READONLY};

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn move_file(db: &Database, file_name: String, new_file_name: String, replace_if_existing: bool) -> Result<(), VCError> {
    let full = file_name.clone();
    let (hierarchy, name) = match split_path(&file_name) {
        Some(t) => t,
        None => { return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)) }
    }; 
    
    let r = db.r_transaction()?;

    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full[..])? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };    

    let full_new = new_file_name.clone();
    let (hierarchy_new, name_new) = match split_path(&new_file_name) {
        Some(t) => t,
        None => { return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)) }
    }; 

    // check if dest exists
    if let Some(existing_win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &full_new[..])? {
        if !replace_if_existing {
            return Err(VCError::VFSError(STATUS_OBJECT_NAME_COLLISION));
        }
        
        if &existing_win_file.0.stat.attributes.value & FILE_ATTRIBUTE_READONLY > 0 {
            return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
        }

        // can't move or rename a file to an already existing directory and vice versa
        match (&win_file.0.entry, &existing_win_file.0.entry) {
            (WinFileEntry::Directory(_), WinFileEntry::File(_)) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
            (WinFileEntry::Directory(_), WinFileEntry::Directory(_)) => return Err(VCError::VFSError(STATUS_OBJECT_NAME_INVALID)),
            _ => ()
        }
    }    

    // move dir and all children
    let rw = db.rw_transaction()?;
    if let WinFileEntry::Directory(_) = win_file.0.entry {
        let children = r.scan().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_hierarchy)?
            .start_with(&win_file.0.hierarchy[..])
            .filter(|w| w.0.hierarchy == &name[..])
            .collect::<Vec<_>>();
        
        for child in children {
            move_win_file(&rw, child, name_new, hierarchy, hierarchy_new)?
        }
    } 
    move_win_file(&rw, win_file, name_new, hierarchy, hierarchy_new)?;
    rw.commit()?;

    Ok(())
}

fn move_win_file(rw: &RwTransaction, win_file: WorkingWinFile, name_new: &str, hierarchy: &str, hierarchy_new: &str) -> Result<(), VCError> {
    let mut win_file_new = win_file.clone();
    win_file_new.0.hierarchy = win_file_new.0.hierarchy.replacen(hierarchy, hierarchy_new, 1);
    win_file_new.0.name = name_new.to_owned();
    Ok(rw.update(win_file, win_file_new)?)
}