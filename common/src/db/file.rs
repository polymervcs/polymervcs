use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{blob::BlobId, uuidid::uuid_id};

uuid_id! {
    #[derive(Default)]
    pub struct FileId(pub Uuid);
}

impl FileId {
    /// The parent every commit's root folder has in `Ancestry`, which is no file or folder.
    pub const ROOT_PARENT: FileId = FileId(Uuid::nil());
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Default, Clone)]
pub enum FileEntry {
	File(Vec<BlobId>),
    #[default]
    Directory,
}

impl FileEntry {
    #[must_use]
    pub fn is_dir(&self) -> bool {
        match self {
            FileEntry::File(_) => false,
            FileEntry::Directory => true,
        }
    }
}
