use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1, version = 1)]
#[native_db(primary_key(get_primary_key))]
pub struct BlobSize {
    pub min: u32,
    pub average: u32,
    pub max: u32
}

impl BlobSize {
    pub fn key() -> u8 {
        0
    }
    
    fn get_primary_key(&self) -> u8 {
        BlobSize::key()
    }
}