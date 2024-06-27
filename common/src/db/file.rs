use std::path::PathBuf;

use chrono::{DateTime, Utc};
use native_db::{transaction::RTransaction, ToKey};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::vcerror::VCError;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Clone, Copy)]
pub struct FileId(pub Uuid);

impl FileId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        FileId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for FileId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum FileEntry<T> {
	File(T),
    Directory,
}

pub trait File {
    fn file_id(&self) -> &FileId;
    fn size(&self, blob_path: &PathBuf) -> Result<usize, VCError>;
}
