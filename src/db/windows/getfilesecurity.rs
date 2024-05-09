use native_db::Database;
use winapi::shared::ntstatus::STATUS_FILE_INVALID;

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn get_file_security(db: &Database, file_name: String) -> Result<SecurityDescriptor, VCError> {
    let r = db.r_transaction()?;
    
    let win_file = if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? {
        win_file
    } else {
        return Err(VCError::VFSError(STATUS_FILE_INVALID));
    };

    SecurityDescriptor::new_from_str(win_file.0.stat.security_descriptor)
}
