use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::file::FileId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct WorkingAncestriesId(pub Uuid);

impl WorkingAncestriesId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        WorkingAncestriesId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for WorkingAncestriesId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1, version = 1)]
#[native_db]
pub struct WorkingAncestries {
    #[primary_key]
    pub working_ancestries_id: WorkingAncestriesId,
    #[secondary_key]
    pub parent_file_id: Option<FileId>,
    #[secondary_key(unique)]
    pub path: String,
    #[secondary_key(unique)]
    pub file_id: FileId,
    pub last_write_time: DateTime<Utc>,
}
