use bytes::Bytes;
use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug, Clone, Copy)]
pub struct BlobId(blake3::Hash);

impl BlobId {
    pub fn new(input: &[u8]) -> Self {
        BlobId(blake3::hash(input))
    }

    pub fn as_key(&self) -> &[u8] {
        self.0.as_bytes().as_slice()
    }
}

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug)]
#[native_model(id = 20, version = 1)]
#[native_db(primary_key(get_primary_key))]
pub struct Blob {
    pub blob_id: BlobId,
    pub bytes: Bytes
}

impl Blob {
    pub fn get_primary_key(&self) -> &[u8] {
        self.blob_id.as_key()
    }    
}
