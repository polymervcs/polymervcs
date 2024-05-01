use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use super::{winfile::WinFile, winfileclosuretable::WinFileClosureTable, winfilehierarchy::WinFileHierarchy};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 2, version = 1)]
#[native_db(primary_key(get_primary_key), secondary_key(get_secondary_key))]
pub struct CommitedWinFile(pub WinFile<Vec<blake3::Hash>>);

impl CommitedWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.0.win_file_id.as_u128()
    }

    pub fn get_secondary_key(&self) -> &String {
        &self.0.name
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 5, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key),
)]
pub struct CommittedWinFileHierarchy(pub WinFileHierarchy);

impl CommittedWinFileHierarchy {
    pub fn get_primary_key(&self) -> u128 {
        self.0.win_file_id.as_u128()
    }

    pub fn get_secondary_key(&self) -> &String {
        &self.0.hierarchy
    }
}