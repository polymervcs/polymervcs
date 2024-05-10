use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use crate::db::windows::winfile::WinFile;

use super::blob::BlobId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 4, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
    secondary_key(get_secondary_key_hierarchy),
    secondary_key(get_secondary_key_full),
)]
pub struct CommitedWinFile(pub WinFile<Vec<BlobId>>);

impl CommitedWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.0.win_file_id.0.as_u128()
    }

    pub fn get_secondary_key_name(&self) -> &String {
        &self.0.name
    }

    pub fn get_secondary_key_hierarchy(&self) -> &String {
        &self.0.hierarchy
    }

    pub fn get_secondary_key_full(&self) -> String {
        format!("{}{}", self.0.hierarchy, self.0.name)
    }
}
