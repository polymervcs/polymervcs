use chrono::{DateTime, Utc};
use native_db::transaction::RTransaction;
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

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum FileEntry<T> {
	File(T),
    Directory,
}

pub trait File {
    fn win_file_id(&self) -> &FileId;
    fn size(&self, r: &RTransaction) -> Result<usize, VCError>;
}
