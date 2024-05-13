use dokan::FileInfo;
use native_db::{transaction::RTransaction, Database, Input};
use winapi::shared::ntstatus::STATUS_ACCESS_DENIED;

use crate::{db::vc::{committedwinfile::{CommittedWinFile, CommittedWinFileKey}, iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, vcerror::VCError};

pub fn get_file_info(db: &Database, file_name: String) -> Result<FileInfo, VCError> {
    let r = db.r_transaction()?;
    
    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        return file_info(&r, working);
    } else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        return file_info(&r, committed);
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}

fn file_info<T: Input + IsWinFile<U>, U>(r: &RTransaction, file: T) -> Result<FileInfo, VCError> {
    let (is_directory, file_size) = file.win_file_size(&r)?;
    let file_index = file.win_file().win_file_id.as_key() as u64;
    let stat = &file.win_file().stat;
    
    return Ok(FileInfo {
        attributes: stat.attributes.get_output(is_directory),
        creation_time: stat.creation_time.into(),
        last_access_time: stat.last_access_time.into(),
        last_write_time: stat.last_write_time.into(),
        file_size: file_size as u64,
        number_of_links: 1,
        file_index,
    });
}
