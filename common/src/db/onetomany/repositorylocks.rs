use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{lock::LockId, repository::RepositoryId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct RepositoryLocksId(pub Uuid);

impl RepositoryLocksId {
    pub fn default() -> Self {
        Self(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        RepositoryLocksId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for RepositoryLocksId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

impl ToKey for &RepositoryLocksId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 103, version = 1)]
#[native_db]
pub struct RepositoryLocks {
    #[primary_key]
    pub repository_locks_id: RepositoryLocksId,
    #[secondary_key]
    pub repository_id: RepositoryId,
    #[secondary_key(unique)]
    pub lock_id: LockId,
}
