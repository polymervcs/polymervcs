use common::{db::winfile::WinFile, dbfs::windows::securitydescriptor::SecurityDescriptor, vcerror::VCError};
use native_db::{Database, Input};
use winapi::shared::ntstatus::STATUS_FILE_INVALID;

use common::db::{get_committed_from_file_name, get_working_from_file_name};

pub fn get_file_security(db: &Database, file_name: String) -> Result<SecurityDescriptor, VCError> {
    let r = db.r_transaction()?;
    
    if let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? {
        get(&working)
    } else if let Some((committed, _)) = get_committed_from_file_name(&r, &file_name[..])? {
        get(&committed)
    } else {
        Err(VCError::VFSError(STATUS_FILE_INVALID))
    }   
}

fn get<T: Input + WinFile>(file: &T) -> Result<SecurityDescriptor, VCError> {
    SecurityDescriptor::new_from_str(&file.stat().security_descriptor[..])
}