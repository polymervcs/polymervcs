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
}

impl ToKey for BlobId {
    fn to_key(&self) -> native_db::Key {
        native_db::Key::new(Vec::from(self.0.as_bytes().as_slice()))
    }
}

#[derive(Serialize, Deserialize, Eq, PartialEq, Debug)]
#[native_model(id = 20, version = 1)]
#[native_db]
pub struct Blob {
    #[primary_key]
    pub blob_id: BlobId,
    pub bytes: Bytes
}
