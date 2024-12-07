use native_db::*;
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{branch::BranchId, commit::CommitId, datetime::DateTime};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct BranchCommitsId(pub Uuid);

impl BranchCommitsId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        BranchCommitsId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for BranchCommitsId {
    fn to_key(&self) -> native_db::Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["BranchCommitsId".to_string()]
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 101, version = 1)]
#[native_db]
pub struct BranchCommits {
    #[primary_key]
    pub branch_commits_id: BranchCommitsId,
    #[secondary_key]
    pub branch_id: BranchId,
    #[secondary_key(unique)]
    pub commit_id: CommitId,
}
