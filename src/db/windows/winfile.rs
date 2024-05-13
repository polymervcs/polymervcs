use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::vcerror::VCError;

use super::winfilestat::WinFileStat;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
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
pub struct WinFile<T> {
    pub win_file_id: WinFileId,
    pub name: String,
    pub hierarchy: String,

    pub stat: WinFileStat,
    pub entry: WinFileEntry<T>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum WinFileEntry<T> {
	File(T),
    Directory(WinFileDirectory),
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WinFileDirectory { }
