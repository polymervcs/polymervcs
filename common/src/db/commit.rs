use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::file::FileId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct CommitId(pub Uuid);

impl CommitId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        CommitId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[native_model(id = 22, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_root_win_file_id, unique),
    secondary_key(get_secondary_key_creation_time, unique),
)]
pub struct Commit {
    pub commit_id: CommitId,
    pub root_win_file_id: FileId,
    pub message: String,
    pub creation_time: DateTime<Utc>
}

impl Commit {
    pub fn get_primary_key(&self) -> Uuid {
        self.commit_id.0
    }

    pub fn get_secondary_key_root_win_file_id(&self) -> Uuid {
        self.root_win_file_id.0
    }

    pub fn get_secondary_key_creation_time(&self) -> String {
        self.creation_time.to_rfc3339()
    }
}