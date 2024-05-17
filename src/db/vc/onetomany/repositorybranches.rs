use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::vc::{branch::BranchId, repository::RepositoryId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct RepositoryBranchesId(pub Uuid);

impl RepositoryBranchesId {
    pub fn default() -> Self {
        Self(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        RepositoryBranchesId(Uuid::new_v7(timestamp))
    }

    pub fn as_key(&self) -> u128 {
        self.0.as_u128()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 9, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_repository_id),
    secondary_key(get_secondary_key_branches_id, unique),
)]
pub struct RepositoryBranches {
    pub repository_branches_id: RepositoryBranchesId,
    pub repository_id: RepositoryId,
    pub branch_id: BranchId,
}

impl RepositoryBranches {
    pub fn get_primary_key(&self) -> u128 {
        self.repository_branches_id.as_key()
    }

    pub fn get_secondary_key_repository_id(&self) -> u128 {
        self.repository_id.as_key()
    }

    pub fn get_secondary_key_branches_id(&self) -> u128 {
        self.branch_id.as_key()
    } 
}