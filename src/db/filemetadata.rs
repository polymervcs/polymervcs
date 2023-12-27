use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[native_model(id = 1, version = 1)]
#[native_db]
pub struct FileMetadata {
    #[primary_key]
    pub id: u64,
    pub name: String,
    pub blob_hashes: Vec<u64>,
}
