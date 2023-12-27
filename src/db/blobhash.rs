use std::fmt::{Display, self};

use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct BlobHash {
    pub hash: u64,
    pub data_size: u16,
}

impl Display for BlobHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "hash: {} | data_size: {}", self.hash, self.data_size)
      }
}