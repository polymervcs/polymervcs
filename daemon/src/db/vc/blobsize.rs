use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct BlobSize {
    pub min: u32,
    pub average: u32,
    pub max: u32
}
