use native_db::Database;
use winapi::shared::ntstatus::{STATUS_ACCESS_DENIED, STATUS_DIRECTORY_NOT_EMPTY, STATUS_INVALID_DEVICE_REQUEST};

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn delete_directory(db: &Database, file_name: String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        if let WinFileEntry::File(_) = &win_file.0.entry {
            return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
        }
        
        if &win_file.0.name == "" {
            // Root directory can't be deleted.
            return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
        }

        let hierarchy = win_file.0.hierarchy.clone();
        let no_children = r.scan().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_hierarchy)?
            .start_with(&hierarchy[..])
            .filter(|w| w.0.hierarchy.len() != hierarchy.len())
            .peekable()
            .peek()
            .is_none();

        if !no_children {
            return Err(VCError::VFSError(STATUS_DIRECTORY_NOT_EMPTY));
        }

        let rw = db.rw_transaction()?;
        rw.remove(win_file)?;
        rw.commit()?;

        return Ok(());
    } 

    Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST))
}
