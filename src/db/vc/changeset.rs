use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct ChangesetId(pub Uuid);

impl ChangesetId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        ChangesetId(Uuid::new_v7(timestamp))
    }

    pub fn as_key(&self) -> u128 {
        self.0.as_u128()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 3, version = 1)]
#[native_db(primary_key(get_primary_key))]
pub struct Changeset {
    pub changeset_id: ChangesetId,
    pub creation_time: DateTime<Utc>
}

impl Changeset {
    pub fn get_primary_key(&self) -> u128 {
        self.changeset_id.as_key()
    }
}