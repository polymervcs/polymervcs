use dokan::FileInfo;
use native_db::Database;
use winapi::shared::ntstatus::STATUS_ACCESS_DENIED;

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn get_file_info(db: &Database, file_name: String) -> Result<FileInfo, VCError> {
    let r = db.r_transaction()?;
    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        
        let (is_directory, file_size) = match win_file.0.entry {
            WinFileEntry::File(bytes) =>(false, bytes.len() as u64),
            WinFileEntry::Directory(_) => (true, 0),
        };
        
        return Ok(FileInfo {
            attributes: win_file.0.stat.attributes.get_output(is_directory),
            creation_time: win_file.0.stat.creation_time,
            last_access_time: win_file.0.stat.last_access_time,
            last_write_time: win_file.0.stat.last_write_time,
            file_size,
            number_of_links: 1,
            file_index: win_file.0.win_file_id.to_u128_le() as u64,
        });
    // } else if let Some(win_file) = r.get().secondary::<CommitedWinFile>(CommitedWinFileKey::get_secondary_key_full, &file_name[..])? {
    //     let win_file = win_file.0;
    //     return Ok(FileInfo {
    //         attributes: win_file.stat.attributes.get_output(false),
    //         creation_time: win_file.stat.creation_time,
    //         last_access_time: win_file.stat.last_access_time,
    //         last_write_time: win_file.stat.last_write_time,
    //         file_size: 1_000u64, //win_file.stat.file_size,
    //         number_of_links: 1,
    //         file_index: 0u64 //win_file.stat.file_metadata_id,
    //     });
    }

    // neither commited nor working file exists
    return Err(VCError::VFSError(STATUS_ACCESS_DENIED));
}
