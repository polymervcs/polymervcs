use chrono::{DateTime, Utc};
use native_db::transaction::RTransaction;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::vcerror::VCError;

use super::winfilestat::WinFileStat;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Clone, Copy)]
pub struct WinFileId(pub Uuid);

impl WinFileId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        WinFileId(Uuid::new_v7(timestamp))
    }

    pub fn as_key(&self) -> u128 {
        self.0.as_u128()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum WinFileEntry<T> {
	File(T),
    Directory,
}

pub trait WinFile {
    fn win_file_id(&self) -> &WinFileId;
    fn name(&self) -> &str;
    fn hierarchy(&self) -> &str;
    fn stat(&self) -> &WinFileStat;
    fn size(&self, r: &RTransaction) -> Result<usize, VCError>;
}
