use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::winfile::WinFileId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct WorkingAncestriesId(pub Uuid);

impl WorkingAncestriesId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        WorkingAncestriesId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_parent_win_file_id),
    secondary_key(get_secondary_key_full_path, unique),
    secondary_key(get_secondary_key_win_file_id, unique),
)]
pub struct WorkingAncestries {
    pub working_ancestries_id: WorkingAncestriesId,
    pub parent_win_file_id: Option<WinFileId>,
    pub full_path: String,
    pub win_file_id: WinFileId,
}

impl WorkingAncestries {
    pub fn get_primary_key(&self) -> Uuid {
        self.working_ancestries_id.0
    }

    pub fn get_secondary_key_parent_win_file_id(&self) -> Uuid {
        match self.parent_win_file_id {
            Some(parent_win_file_id) => parent_win_file_id.0,
            None => Uuid::from_u128(0u128),
        }
    } 

    pub fn get_secondary_key_full_path(&self) -> &str {
        &self.full_path
    }

    pub fn get_secondary_key_win_file_id(&self) -> Uuid {
        self.win_file_id.0
    }

    pub fn get_parent_win_file_id(&self) -> WinFileId {
        self.parent_win_file_id.unwrap_or(WinFileId(Uuid::from_u128(0u128)))
    }

    pub fn ext_get_secondary_key_parent_win_file_id() -> WorkingAncestriesKey {
        WorkingAncestriesKey::get_secondary_key_parent_win_file_id
    }

    pub fn ext_get_secondary_key_full_path() -> WorkingAncestriesKey {
        WorkingAncestriesKey::get_secondary_key_full_path
    }

    pub fn ext_get_secondary_key_win_file_id() -> WorkingAncestriesKey {
        WorkingAncestriesKey::get_secondary_key_win_file_id
    }
}
