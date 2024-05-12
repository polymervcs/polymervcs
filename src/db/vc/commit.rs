use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::vc::commitops::CommitOp;

use super::branch::BranchId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct CommitId(pub Uuid);

impl CommitId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        CommitId(Uuid::new_v7(timestamp))
    }

    pub fn as_key(&self) -> u128 {
        self.0.as_u128()
    }
}


#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[native_model(id = 4, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_branch)
)]
pub struct Commit {
    pub commit_id: CommitId,
    pub branch_id: BranchId,
    pub ops: Vec<CommitOp>,
    pub creation_time: DateTime<Utc>
}

impl Commit {
    pub fn get_primary_key(&self) -> u128 {
        self.commit_id.as_key()
    }

    pub fn get_secondary_key_branch(&self) -> u128 {
        self.branch_id.as_key()
    }
}