use serde::{Deserialize, Serialize};

use super::blobhash::BlobHash;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Blob {
    pub blob_hash: BlobHash,
    pub bytes: Vec<u8>
}