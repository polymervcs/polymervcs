use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_DIRECTORY_NOT_EMPTY, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::{has_children, vc::{iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, vcerror::VCError};

use super::winfile::WinFileEntry;

pub fn delete_directory(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? else {
        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    };
        
    if let WinFileEntry::File(_) = &win_file.win_file().entry {
        return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
    }
    
    if &win_file.win_file().name == "" {
        // Root directory can't be deleted.
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    }

    if has_children(&r, &win_file, WorkingWinFileKey::get_secondary_key_hierarchy, &file_name[..])? {
        return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
    }

    let rw = db.rw_transaction()?;
    rw.remove(win_file)?;
    rw.commit()?;

    Ok(())    
}
