use serde::{Deserialize, Serialize};

use super::file::{FileEntry, FileId};
use crate::paths::RepoPath;

/// A file or folder as one commit or more has it: where it is, and what it holds. A file or folder whose contents, or
/// whose path, differ from the parent commit's gets a new `FileId`, so each one has the one path, in every commit
/// that has it.
#[derive(Serialize, Deserialize, PartialEq, Debug, Default, Clone, toasty::Model)]
pub struct CommittedFile {
    #[key]
    pub file_id: FileId,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[index]
    pub revision: u64,
    pub path: RepoPath,
    #[column(type = text)]
    pub entry: toasty::Json<FileEntry>,
}

impl CommittedFile {
    pub async fn get_or_err(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<CommittedFile, anyhow::Error> {
        let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(db).await? else {
            return Err(anyhow::anyhow!("CommittedFile {:?} not found", file_id));
        };

        Ok(committed_file)
    }
}
