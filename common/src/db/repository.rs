use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::blobsize::BlobSize;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct RepositoryId(pub Uuid);

impl RepositoryId {
    pub fn default() -> Self {
        RepositoryId(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        RepositoryId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 25, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name)
)]
pub struct Repository {
    pub repository_id: RepositoryId,
    pub name: String,
    pub creation_time: DateTime<Utc>,
    pub blob_size: BlobSize
}

impl Repository {
    pub fn get_primary_key(&self) -> Uuid {
        self.repository_id.0
    }

    pub fn get_secondary_key_name(&self) -> &str {
        &self.name[..]
    }
}