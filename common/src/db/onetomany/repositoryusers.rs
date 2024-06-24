use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{lock::LockId, repository::RepositoryId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct RepositoryUsersId(pub Uuid);

impl RepositoryUsersId {
    pub fn default() -> Self {
        Self(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        RepositoryUsersId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 15, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_repository_id),
    secondary_key(get_secondary_key_locks_id, unique),
)]
pub struct RepositoryUsers {
    pub repository_users_id: RepositoryUsersId,
    pub repository_id: RepositoryId,
    pub user_id: LockId,
}

impl RepositoryUsers {
    pub fn get_primary_key(&self) -> Uuid {
        self.repository_users_id.0
    }

    pub fn get_secondary_key_repository_id(&self) -> Uuid {
        self.repository_id.0
    }

    pub fn get_secondary_key_locks_id(&self) -> Uuid {
        self.user_id.0
    } 
}