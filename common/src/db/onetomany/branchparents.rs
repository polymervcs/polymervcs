use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::{branch::BranchId, commit::CommitId, datetime::DateTime}, pvcserror::PVCSError};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Parent {
    Branch(BranchId),
    Commit(CommitId),
}

impl Default for Parent {
    fn default() -> Self {
        Parent::Branch(BranchId::default())
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct BranchParentsId(pub Uuid);

impl BranchParentsId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.as_second() as u64, time.0.subsec_nanosecond() as u32);
        BranchParentsId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for BranchParentsId {
    fn to_key(&self) -> native_db::Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["BranchParentsId".to_string()]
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

impl BranchParents {
    pub fn get(r: &RTransaction, branch_id: &BranchId) -> Result<Option<BranchParents>, PVCSError> {
        Ok(r.get().secondary::<BranchParents>(BranchParentsKey::branch_id, branch_id)?)
    }
}
