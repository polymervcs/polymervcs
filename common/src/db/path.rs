use serde::{Deserialize, Serialize};

use crate::{db::file::FileId, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct FilePath {
    #[key]
    pub file_id: FileId,
    pub file_path: String,
}

impl FilePath {
    pub async fn get(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<Option<FilePath>, PVCSError> {
        Ok(FilePath::filter_by_file_id(file_id).first().exec(db).await?)
    }

    pub async fn get_or_err(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FilePath, PVCSError> {
        let Some(path) = FilePath::get(db, file_id).await? else {
            return Err(PVCSError::PathError(format!("Path with {:?} not found", &file_id)));
        };

        Ok(path)
    }
}
