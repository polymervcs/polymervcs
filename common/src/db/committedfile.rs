use std::path::PathBuf;

use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use crate::vcerror::VCError;

use super::{blob::{Blob, BlobId}, file::{File, FileEntry, FileId}};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1002, version = 1)]
#[native_db(
    primary_key(get_primary_key),
)]
pub struct CommittedFile {
    #[primary_key]
    pub file_id: FileId,
    pub entry: FileEntry<Vec<BlobId>>,
}

impl File for CommittedFile {    
    fn file_id(&self) -> &FileId {
        &self.file_id
    }
    
    fn size(&self, path_buf: &PathBuf) -> Result<usize, VCError> {
        match &self.entry { // FIXME: directory sizes
            FileEntry::File(blob_ids) => {
                let mut size = 0usize;
                for blob_id in blob_ids {
                    let Some(blob) = Blob::read(path_buf, blob_id) else {
                        return Err(VCError::BlobError);
                    };
                    size = size + blob.bytes.len();
                }
                Ok(size)
            },
            FileEntry::Directory => Ok(0usize),
        }
    }
}
