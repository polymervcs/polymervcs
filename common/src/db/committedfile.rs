use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use super::file::{FileEntry, FileId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1002, version = 1)]
#[native_db]
pub struct CommittedFile {
    #[primary_key]
    pub file_id: FileId,
    pub entry: FileEntry,
}