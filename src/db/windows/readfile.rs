use std::cmp::min;

use bytes::Bytes;
use native_db::Database;
use winapi::shared::ntstatus::STATUS_INVALID_DEVICE_REQUEST;

use crate::{db::{split_path, vc::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}}, dbfs::windows::{fileattributes::FileAttributes, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};

pub fn read_file(db: &Database, file_name: String, buffer_length: usize, offset: usize) -> Result<Bytes, VCError> {
    let r = db.r_transaction()?;

    if let Some(win_file) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        let bytes = match win_file.0.entry {
            WinFileEntry::File(bytes) => bytes.freeze(),
            WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
        };        

        let len = min(bytes.len(), buffer_length - offset);

        let bytes = bytes.slice(offset..offset + len);
        return Ok(bytes);

    // } else if let Some(win_file) = r.get().secondary::<CommitedWinFile>(CommitedWinFileKey::get_secondary_key_full, &file_name[..])? {
    //     let blob_hashes = match win_file.0.entry {
    //         super::winfile::WinFileEntry::File(blob_hashes) => blob_hashes,
    //         super::winfile::WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
    //     };   
        
    //     let mut running_offset = offset;
    //     for blob_hash in &blob_hashes {
    //         let bytes = match r.get().primary::<Blob>(Blob { blob_hash: *blob_hash, bytes: Bytes::new(), }.native_db_primary_key())? {
    //             Some(blob) => blob.bytes,
    //             None => return Ok(Bytes::new()),
    //         };

    //         if running_offset > bytes.len() {
    //             running_offset -= bytes.len();
    //             continue;
    //         }

    //         let read_length = min(buffer_length, bytes.len() - running_offset);
    //         let bytes = bytes.slice(running_offset..running_offset + read_length);
    //         return Ok(bytes);        
    //     }

    //     return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    } 
    
    return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
}
