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
    fn get_all(r: &RTransaction) -> Result<Vec<CommittedFile>, PVCSError> {
        Ok(r.scan().primary::<CommittedFile>()?.all()?
            .filter_map(|x| x.ok())
            .collect::<Vec<_>>())
    }
}