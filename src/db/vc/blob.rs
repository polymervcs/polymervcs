use bytes::Bytes;
use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug)]
#[native_model(id = 0, version = 1)]
#[native_db(primary_key(get_primary_key))]
pub struct Blob {
    pub blob_hash: blake3::Hash,
    pub bytes: Bytes
}

impl Blob {
    pub fn get_primary_key(&self) -> &[u8] {
        self.blob_hash.as_bytes().as_slice()
    }    
}
