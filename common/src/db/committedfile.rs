use std::io;

use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use uuid::Uuid;
use winapi::shared::ntstatus::STATUS_INVALID_DEVICE_STATE;

use crate::vcerror::VCError;

use super::{blob::{Blob, BlobId}, file::{File, FileEntry, FileId}};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 7, version = 1)]
#[native_db(
    primary_key(get_primary_key),
)]
pub struct CommittedFile {
    pub win_file_id: FileId,
    pub entry: FileEntry<Vec<BlobId>>,
}

impl CommittedFile {
    pub fn get_primary_key(&self) -> Uuid {
        self.win_file_id.0
    }
}

impl File for CommittedFile {    
    fn win_file_id(&self) -> &FileId {
        &self.win_file_id
    }
    
    fn size(&self, r: &transaction::RTransaction) -> Result<usize, VCError> {
        match &self.entry { // FIXME: directory sizes
            FileEntry::File(blob_ids) => {
                let mut size = 0usize;
                for blob_id in blob_ids {
                    let Some(blob) = r.get().primary::<Blob>(blob_id.as_key())? else {
                        return Err(VCError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, "SIZE ERROR")));
                    };
                    size = size + blob.bytes.len();
                }
                Ok(size)
            },
            FileEntry::Directory => Ok(0usize),
        }
    }
}
