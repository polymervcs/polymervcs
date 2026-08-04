
use native_db::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::datetime::DateTime;

use super::blob::BlobId;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Default, Clone, Copy, toasty::Embed)]
pub struct FileId(pub Uuid);

impl FileId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.as_second() as u64, time.0.subsec_nanosecond() as u32);
        FileId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for FileId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["FileId".to_string()]
    }
}

impl ToKey for &FileId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["FileId".to_string()]
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum FileEntry {
	File(Vec<BlobId>),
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
