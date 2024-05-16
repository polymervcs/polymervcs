use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::commit::{Commit, CommitId};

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

    pub fn as_key(&self) -> u128 {
        self.0.as_u128()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_creation_time, unique)
)]
pub struct Branch {
    pub branch_id: BranchId,
    pub parent_commit_id: Option<CommitId>,

    pub name: String,
    pub creation_time: DateTime<Utc>
}

impl Branch {
    pub fn get_primary_key(&self) -> u128 {
        self.branch_id.as_key()
    }

    pub fn get_secondary_key_creation_time(&self) -> String {
        self.creation_time.to_rfc3339()
    }

    pub fn new(time: DateTime<Utc>, parent_commit_id: Option<CommitId>, name: String) -> Self {
        Self {
            branch_id: BranchId::new(time),
            parent_commit_id,
            name,
            creation_time: time,
        }
    }
}