use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct BranchId(pub Uuid);

impl BranchId {
    pub fn default() -> Self {
        BranchId(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        BranchId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 5, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
    secondary_key(get_secondary_key_creation_time, unique),
)]
pub struct Branch {
    pub branch_id: BranchId,
    pub name: String,
    pub creation_time: DateTime<Utc>
}

impl Branch {
    pub fn get_primary_key(&self) -> Uuid {
        self.branch_id.0
    }

    pub fn get_secondary_key_name(&self) -> &str {
        &self.name
    }

    pub fn get_secondary_key_creation_time(&self) -> DateTime<Utc> {
        self.creation_time
    }
}