use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::vc::{branch::BranchId, commit::CommitId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct BranchCommitsId(pub Uuid);

impl BranchCommitsId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        BranchCommitsId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 7, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_branch_id),
    secondary_key(get_secondary_key_commit_id, unique),
)]
pub struct BranchCommits {
    pub branch_commits_id: BranchCommitsId,
    pub branch_id: BranchId,
    pub commit_id: CommitId,
}

impl BranchCommits {
    pub fn get_primary_key(&self) -> Uuid {
        self.branch_commits_id.0
    }   

    pub fn get_secondary_key_branch_id(&self) -> Uuid {
        self.branch_id.0
    } 

    pub fn get_secondary_key_commit_id(&self) -> Uuid {
        self.commit_id.0
    } 
}