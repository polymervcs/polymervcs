use bytes::BytesMut;
use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 2, version = 1)]
#[native_db(primary_key(get_primary_key))]
pub struct WorkingFileData {
    pub file_id_and_blob_hash: blake3::Hash,
    pub bytes: BytesMut,
}

impl WorkingFileData {
    pub fn get_primary_key(&self) -> &[u8] {
        self.file_id_and_blob_hash.as_bytes().as_slice()
    }
}
