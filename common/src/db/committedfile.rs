use std::collections::HashMap;

use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use crate::pvcserror::PVCSError;

use super::file::{FileEntry, FileId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1002, version = 1)]
#[native_db]
pub struct CommittedFile {
    #[primary_key]
    pub file_id: FileId,
    pub entry: FileEntry,
}

impl CommittedFile {
    pub fn get(r: &RTransaction, file_id: &FileId) -> Result<Option<CommittedFile>, PVCSError> { 
        Ok(r.get().primary::<CommittedFile>(file_id)?)
    }
}