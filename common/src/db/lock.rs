use native_db::*;
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::datetime::DateTime;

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

    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.as_second() as u64, time.0.subsec_nanosecond() as u32);
        LockId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for LockId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["LockId".to_string()]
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
    pub creation_time: DateTime
}