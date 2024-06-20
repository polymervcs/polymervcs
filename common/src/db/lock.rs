use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum LockType {
    Active,
    Retained,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct LockId(pub Uuid);

impl LockId {
    pub fn default() -> Self {
        LockId(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        LockId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 24, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_file_path),
    secondary_key(get_secondary_key_creation_time),
)]
pub struct Lock {
    pub lock_id: LockId,
    pub file_path: String,
    pub lock_type: LockType,
    pub creation_time: DateTime<Utc>
}

impl Lock {
    pub fn get_primary_key(&self) -> Uuid {
        self.lock_id.0
    }

    pub fn get_secondary_key_file_path(&self) -> &str {
        &self.file_path
    }

    pub fn get_secondary_key_creation_time(&self) -> DateTime<Utc> {
        self.creation_time
    }
}