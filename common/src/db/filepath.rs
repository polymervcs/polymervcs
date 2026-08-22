use serde::{Deserialize, Serialize};

use crate::{db::file::FileId, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct FilePath {
    #[key]
    pub file_id: FileId,
    #[index]
    pub creation_time: jiff::Timestamp,
    pub file_path: String,
}

impl FilePath {
    pub async fn get_or_err(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FilePath, PVCSError> {
        let Some(path) = FilePath::filter_by_file_id(file_id).first().exec(db).await? else {
            return Err(PVCSError::PathError(format!("Path with {:?} not found", &file_id)));
        };

        Ok(path)
    }
}
