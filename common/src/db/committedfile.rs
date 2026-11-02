use serde::{Deserialize, Serialize};

use super::file::{FileEntry, FileId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Default, Clone, toasty::Model)]
pub struct CommittedFile {
    #[key]
    pub file_id: FileId,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[index]
    pub revision: u64,
    #[column(type = text)]
    pub entry: toasty::Json<FileEntry>,
}
