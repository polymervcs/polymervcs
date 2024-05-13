use bytes::{Bytes, BytesMut};
use native_db::Database;
use winapi::shared::ntstatus::STATUS_INVALID_DEVICE_REQUEST;

use crate::{db::vc::{blob::Blob, committedwinfile::{CommittedWinFile, CommittedWinFileKey}, iswinfile::IsWinFile, workingwinfile::{WorkingWinFile, WorkingWinFileKey}}, dbfs::windows::readfilebuffer::ReadFileBuffer, vcerror::VCError};

use super::winfile::WinFileEntry;

pub fn read_file(db: &Database, file_name: String, read_file_bufffer: ReadFileBuffer, offset: usize) -> Result<usize, VCError> {
    let r = db.r_transaction()?;

    if let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, &file_name[..])? {
        let bytes = match &working.win_file().entry {
            WinFileEntry::File(bytes) => bytes,
            WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
        };        

        return Ok(read_file_bufffer.fill(bytes, offset));

    } else if let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, &file_name[..])? {
        let blob_hashes = match &committed.win_file().entry {
            super::winfile::WinFileEntry::File(blob_hashes) => blob_hashes,
            super::winfile::WinFileEntry::Directory(_) => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
        };   
        
        let mut running_offset = offset;
        for blob_hash in blob_hashes {
            let bytes = match r.get().primary::<Blob>(blob_hash.as_key())? {
                Some(blob) => blob.bytes,
                None => return Ok(0usize),
            };

            if running_offset > bytes.len() {
                running_offset -= bytes.len();
                continue;
            }

            return Ok(read_file_bufffer.fill(&bytes, running_offset));       
        }

        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
    } 
    
    return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST));
}
