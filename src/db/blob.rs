use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

use super::blobhash::BlobHash;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[native_model(id = 0 , version = 1)]
#[native_db]
pub struct Blob {
    #[primary_key]
    pub id: u64,
    pub blob_hash: BlobHash,
    pub bytes: Vec<u8>
}