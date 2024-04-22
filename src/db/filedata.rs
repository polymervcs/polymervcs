use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 2, version = 1)]
#[native_db]
pub struct FileData {
    #[primary_key]
    pub file_data_id: u64,
    #[secondary_key(unique)]
    pub name: String,

    pub blob_hashes: Vec<blake3::Hash>,
}
