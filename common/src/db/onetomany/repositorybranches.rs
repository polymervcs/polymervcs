use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{branch::BranchId, repository::RepositoryId};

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
}

impl ToKey for RepositoryBranchesId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 102, version = 1)]
#[native_db]
pub struct RepositoryBranches {
    #[primary_key]
    pub repository_branches_id: RepositoryBranchesId,
    #[secondary_key]
    pub repository_id: RepositoryId,
    #[secondary_key(unique)]
    pub branch_id: BranchId,
}
