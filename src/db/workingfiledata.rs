use std::mem::size_of;

use blake3::OUT_LEN;
use bytes::BytesMut;
use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

use super::filemetadata::FileMetadata;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 3, version = 1)]
#[native_db(primary_key(get_primary_key))]
pub struct WorkingFileData {
    pub file_id_and_blob_hash: blake3::Hash,
    pub bytes: BytesMut,
}

impl WorkingFileData {
    pub fn get_primary_key(&self) -> &[u8] {
        self.file_id_and_blob_hash.as_bytes().as_slice()
    }

    pub fn get_file_id_and_blob_hash(file_metadata: &FileMetadata, blob_hash: &blake3::Hash) -> blake3::Hash {
        let mut vec = Vec::with_capacity(size_of::<u64>() + OUT_LEN);
        vec.clear();
        vec.extend_from_slice(&file_metadata.file_metadata_id.to_le_bytes());
        vec.extend_from_slice(blob_hash.as_bytes());
        blake3::hash(&vec)
    }
}
