use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{branch::BranchId, commit::CommitId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum Parent {
    Branch(BranchId),
    Commit(CommitId),
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct BranchParentsId(pub Uuid);

impl BranchParentsId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        BranchParentsId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for BranchParentsId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}


#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 100, version = 1)]
#[native_db]
pub struct BranchParents {
    #[primary_key]
    pub branch_branches_id: BranchParentsId,
    #[secondary_key(unique)]
    pub branch_id: BranchId,
    pub parent: Parent
}
