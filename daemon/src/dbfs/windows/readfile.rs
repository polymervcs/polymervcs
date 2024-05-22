use common::{db::{blob::Blob, winfile::WinFileEntry}, dbfs::windows::readfilebuffer::ReadFileBuffer, vcerror::VCError};
use native_db::Database;
use winapi::shared::ntstatus::STATUS_INVALID_DEVICE_REQUEST;

use common::db::{get_committed_from_file_name, get_working_from_file_name};

pub fn read_file(db: &Database, file_name: String, read_file_bufffer: ReadFileBuffer, offset: usize) -> Result<usize, VCError> {
    let r = db.r_transaction()?;

    if let Some((working, _)) = get_working_from_file_name(&r, &file_name[..])? {
        let bytes = match &working.entry.0 {
            WinFileEntry::File(bytes) => bytes,
            WinFileEntry::Directory => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
        };        

        return Ok(read_file_bufffer.fill(bytes, offset));
    } 
    
    if let Some((committed, _)) = get_committed_from_file_name(&r, &file_name[..])? {
        let blob_hashes = match &committed.entry {
            WinFileEntry::File(blob_hashes) => blob_hashes,
            WinFileEntry::Directory => return Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST)),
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
    
    Err(VCError::VFSError(STATUS_INVALID_DEVICE_REQUEST))
}
