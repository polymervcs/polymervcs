use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::vc::winfile::WinFileId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct AncestriesId(pub Uuid);

impl AncestriesId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        AncestriesId(Uuid::new_v7(timestamp))
    }

    pub fn as_key(&self) -> u128 {
        self.0.as_u128()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 8, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_parent_win_file_id),
    secondary_key(get_secondary_key_win_file_id, unique),
)]
pub struct Ancestries {
    pub parent_child_win_file_id: AncestriesId,
    pub parent_win_file_id: WinFileId,
    pub win_file_id: WinFileId,
    pub full_path: String, // USE ME in create_file()                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          
}

impl Ancestries {
    pub fn get_primary_key(&self) -> u128 {
        self.parent_child_win_file_id.as_key()
    }

    pub fn get_secondary_key_parent_win_file_id(&self) -> u128 {
        self.parent_win_file_id.as_key()
    } 

    pub fn get_secondary_key_win_file_id(&self) -> u128 {
        self.win_file_id.as_key()
    }
}