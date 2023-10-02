use serde::{Deserialize, Serialize};

use super::blobhash::BlobHash;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FileMetadata {
    pub name: String,
    pub data_hashes: Vec<BlobHash>,
}
