use native_db::{Database, Input};
use winapi::shared::ntstatus::STATUS_FILE_INVALID;

use crate::{db::vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, winfile::WinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, dbfs::windows::securitydescriptor::SecurityDescriptor, vcerror::VCError};

pub fn get_file_security(db: &Database, file_name: String) -> Result<SecurityDescriptor, VCError> {
    let r = db.r_transaction()?;
    
    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        get(&working)
    } else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        get(&committed)
    } else {
        Err(VCError::VFSError(STATUS_FILE_INVALID))
    }   
}

fn get<T: Input + WinFile>(file: &T) -> Result<SecurityDescriptor, VCError> {
    SecurityDescriptor::new_from_str(&file.stat().security_descriptor[..])
}