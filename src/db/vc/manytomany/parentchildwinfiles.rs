use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::vc::winfile::WinFileId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct ParentChildWinFilesId(pub Uuid);

impl ParentChildWinFilesId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        ParentChildWinFilesId(Uuid::new_v7(timestamp))
    }

    pub fn as_key(&self) -> u128 {
        self.0.as_u128()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 8, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_commit_id),
    secondary_key(get_secondary_key_win_file_id),
)]
pub struct ParentChildWinFiles {
    pub parent_child_win_file_id: ParentChildWinFilesId,
    pub commit_id: WinFileId,
    pub win_file_id: WinFileId,
}

impl ParentChildWinFiles {
    pub fn get_primary_key(&self) -> u128 {
        self.parent_child_win_file_id.as_key()
    }   

    pub fn get_secondary_key_commit_id(&self) -> u128 {
        self.commit_id.as_key()
    } 

    pub fn get_secondary_key_win_file_id(&self) -> u128 {
        self.win_file_id.as_key()
    } 
}