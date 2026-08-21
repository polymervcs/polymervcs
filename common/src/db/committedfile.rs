use serde::{Deserialize, Serialize};

use super::file::{FileEntry, FileId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct CommittedFile {
    #[key]
    pub file_id: FileId,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[column(type = text)]
    pub entry: toasty::Json<FileEntry>,
}
