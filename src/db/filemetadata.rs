use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use native_db::*;
use native_model::{native_model, Model};

use crate::dbfs::windows::fileattributes::FileAttributes;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[native_model(id = 1, version = 1)]
#[native_db]
pub struct FileMetadata {
    #[primary_key]
    pub id: u64,
    #[secondary_key(unique)]
    pub name: String,

    pub file_attributes: FileAttributes,
    pub creation_time: SystemTime,
    pub last_access_time: SystemTime,
    pub last_write_time: SystemTime,
    pub file_size: u64,

    pub blob_hashes: Vec<u64>,
}
