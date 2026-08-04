use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Embed)]
pub enum LockType {
    Active,
    Retained,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Embed)]
pub struct LockId(pub Uuid);

impl LockId {
    pub fn default() -> Self {
        LockId(Uuid::from_u128(0))
    }

    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        LockId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct Lock {
    #[key]
    pub lock_id: LockId,
    #[unique]
    pub file_path: String,
    pub lock_type: LockType,
    pub creation_time: jiff::Timestamp
}
