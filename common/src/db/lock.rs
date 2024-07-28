use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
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

impl ToKey for LockId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1003, version = 1)]
#[native_db]
pub struct Lock {
    #[primary_key]
    pub lock_id: LockId,
    #[secondary_key(unique)]
    pub file_path: String,
    pub lock_type: LockType,
    pub creation_time: DateTime<Utc>
}

impl Lock {
    pub fn get_secondary_key_file_path(&self) -> &str {
        &self.file_path
    }

    pub fn get_secondary_key_creation_time(&self) -> DateTime<Utc> {
        self.creation_time
    }
}