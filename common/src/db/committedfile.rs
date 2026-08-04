use serde::{Deserialize, Serialize};

use crate::pvcserror::PVCSError;

use super::file::{FileEntry, FileId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct CommittedFile {
    #[key]
    pub file_id: FileId,
    #[column(type = text)]
    pub entry: toasty::Json<FileEntry>,
}

impl CommittedFile {
    pub async fn get(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<Option<CommittedFile>, PVCSError> {
        Ok(CommittedFile::filter_by_file_id(file_id).first().exec(db).await?)
    }
}
