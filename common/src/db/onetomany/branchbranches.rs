use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{branch::BranchId, commit::CommitId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct BranchBranchesId(pub Uuid);

impl BranchBranchesId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        BranchBranchesId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 11, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_parent_branch_id),
    secondary_key(get_secondary_branch_id, unique),
)]
pub struct BranchBranches {
    pub branch_branches_id: BranchBranchesId,
    pub parent_branch_id: BranchId,
    pub branch_id: BranchId,
}

impl BranchBranches {
    pub fn get_primary_key(&self) -> Uuid {
        self.branch_branches_id.0
    }   

    pub fn get_secondary_parent_branch_id(&self) -> Uuid {
        self.branch_id.0
    } 

    pub fn get_secondary_branch_id(&self) -> Uuid {
        self.branch_id.0
    } 
}