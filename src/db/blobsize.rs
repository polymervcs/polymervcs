use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 2, version = 1)]
#[native_db]
pub struct BlobSize {
    #[primary_key]
    pub id: u64,

    pub min: u32,
    pub average: u32,
    pub max: u32
}