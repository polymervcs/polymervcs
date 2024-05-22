use common::{db::{winfile::WinFileEntry, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};
use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_DIRECTORY_NOT_EMPTY, STATUS_INVALID_DEVICE_REQUEST};

use common::db::{get_working_from_file_name, has_children};

pub fn delete_directory(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let Some((working, working_ancestries)) = get_working_from_file_name(&r, &file_name[..])? else {
        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    };
    
    let Some(workspace) = r.get().primary::<Workspace>(WorkspaceId::default().0)? else {
        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    };

    if working.win_file_id == workspace.root_win_file_id {
        // Root directory can't be deleted.
        return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
    }

    if let WinFileEntry::File(_) = &working.entry.0 {
        return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
    }

    if has_children(&r, &working_ancestries.win_file_id)? {
        return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
    }

    Ok(())    
}
