use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::blob::BlobId;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Default, Clone, Copy, toasty::Embed)]
pub struct FileId(pub Uuid);

impl FileId {
    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        FileId(Uuid::new_v7(timestamp))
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
