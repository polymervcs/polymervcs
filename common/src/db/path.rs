use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};

use crate::{db::file::FileId, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1004, version = 1)]
#[native_db]
pub struct Path {
    #[primary_key]
    pub file_id: FileId,
    pub path: String,
}

impl Path {
    pub fn get<'a>(db_r: &RTransaction<'a>, file_id: &FileId) -> Result<Option<Path>, PVCSError> {
        Ok(db_r.get().primary::<Path>(file_id)?)
    }

    pub fn get_or_err<'a>(db_r: &RTransaction<'a>, file_id: &FileId) -> Result<Path, PVCSError> {
        let Some(path) = Path::get(&db_r, file_id)? else {
            return Err(PVCSError::PathError(format!("Path with {:?} not found", &file_id)));
        };
        
        Ok(path)
    }
}