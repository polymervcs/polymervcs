use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_DIRECTORY_NOT_EMPTY, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::vc::{winfile::WinFileEntry, workingwinfile::{WorkingWinFile, WorkingWinFileKey}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

pub fn delete_directory(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? else {
        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    };
    
    let Some(workspace) = r.get().primary::<Workspace>(WorkspaceId::default().as_key())? else {
        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    };

    if working.win_file_id == workspace.root_win_file_id {
        // Root directory can't be deleted.
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    }

    if let WinFileEntry::File(_) = &working.entry.1 {
        return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
    }

    if has_children(&r, &working.win_file_id)? {
        return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
    }

    Ok(())    
}
