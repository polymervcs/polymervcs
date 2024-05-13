use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use crate::db::windows::winfile::WinFile;

use super::{blob::BlobId, iswinfile::IsWinFile};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 5, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
    secondary_key(get_secondary_key_hierarchy),
    secondary_key(get_secondary_key_full),
)]
pub struct CommittedWinFile {
    win_file: WinFile<Vec<BlobId>>,
}

impl IsWinFile<Vec<BlobId>> for CommittedWinFile {
    fn new(win_file: WinFile<Vec<BlobId>>) -> Self {
        Self{ win_file }
    }

    fn win_file(&self) -> &WinFile<Vec<BlobId>> {
        &self.win_file
    }

    fn win_file_mut(&mut self) -> &mut WinFile<Vec<BlobId>> {
        &mut self.win_file
    }
}

impl CommittedWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.win_file().win_file_id.as_key()
    }

    pub fn get_secondary_key_name(&self) -> &String {
        &self.win_file().name
    }

    pub fn get_secondary_key_hierarchy(&self) -> &String {
        &self.win_file().hierarchy
    }

    pub fn get_secondary_key_full(&self) -> String {
        format!("{}{}", self.win_file().hierarchy, self.win_file().name)
    }
}
