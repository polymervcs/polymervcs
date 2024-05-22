use common::{db::winfile::WinFile, vcerror::VCError};
use dokan::FileInfo;
use native_db::{transaction::RTransaction, Database, Input};
use winapi::shared::ntstatus::STATUS_ACCESS_DENIED;

use common::db::{get_committed_from_file_name, get_working_from_file_name};

pub fn get_file_info(db: &Database, file_name: String) -> Result<FileInfo, VCError> {
    let r = db.r_transaction()?;
    
    if let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? {
        return file_info(&r, working);
    } else if let Some((committed, _)) = get_committed_from_file_name(&r, &file_name[..])? {
        return file_info(&r, committed);
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}

fn file_info<T: Input + WinFile>(r: &RTransaction, file: T) -> Result<FileInfo, VCError> {
    let file_size = file.size(r)?;
    let file_index = file.win_file_id().0.to_u128_le() as u64;
    let stat = &file.stat();
    
    return Ok(FileInfo {
        attributes: stat.attributes,
        creation_time: stat.creation_time.into(),
        last_access_time: stat.last_access_time.into(),
        last_write_time: stat.last_write_time.into(),
        file_size: file_size as u64,
        number_of_links: 1,
        file_index,
    });
}
