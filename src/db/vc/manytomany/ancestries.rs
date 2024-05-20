use bytes::BytesMut;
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
    secondary_key(get_secondary_key_root_full_id, unique),
    secondary_key(get_secondary_key_win_file_id, unique),
)]
pub struct Ancestries {
    pub parent_child_win_file_id: AncestriesId,
    pub parent_win_file_id: Option<WinFileId>,
    pub root_win_file_id: WinFileId,
    pub full_path: String,
    pub win_file_id: WinFileId,                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            
}

impl Ancestries {
    pub fn get_primary_key(&self) -> u128 {
        self.parent_child_win_file_id.as_key()
    }

    pub fn get_secondary_key_root_full_id(&self) -> Vec<u8> {
        Ancestries::get_root_full_key(&self.root_win_file_id, &self.full_path)        
    }

    pub fn get_secondary_key_parent_win_file_id(&self) -> u128 {
        match self.parent_win_file_id {
            Some(parent_win_file_id) => parent_win_file_id.as_key(),
            None => 0u128,
        }        
    } 

    pub fn get_secondary_key_win_file_id(&self) -> u128 {
        self.win_file_id.as_key()
    }

    pub fn get_root_full_key(root_win_file_id: &WinFileId, full_path: &str) -> Vec<u8> {
        let root_bytes = root_win_file_id.0.as_bytes();
        let full_bytes = full_path.as_bytes();
        let mut bytes = BytesMut::with_capacity(root_bytes.len() + full_bytes.len());
        bytes.extend(root_bytes);
        bytes.extend(full_bytes);
        bytes.into()
    }
}