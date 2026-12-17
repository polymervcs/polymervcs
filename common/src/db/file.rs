use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::blob::BlobId;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Default, Clone, Copy, toasty::Embed)]
pub struct FileId(pub Uuid);

impl FileId {
    pub fn new(time: &jiff::Timestamp) -> Self {
        FileId(crate::db::uuid_v7(time))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Default, Clone)]
pub enum FileEntry {
	File(Vec<BlobId>),
    #[default]
    Directory,
}

impl FileEntry {
    pub fn is_dir(&self) -> bool {
        match self {
            FileEntry::File(_) => false,
            FileEntry::Directory => true,
        }
    }
}
