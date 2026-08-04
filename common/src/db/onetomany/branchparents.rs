use ignorable::PartialEq;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::{branch::{Branch, BranchId}, commit::CommitId, datetime::DateTime}, pvcserror::PVCSError};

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

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy, toasty::Embed)]
pub struct BranchParentsId(pub Uuid);

impl BranchParentsId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.as_second() as u64, time.0.subsec_nanosecond() as u32);
        BranchParentsId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct BranchParents {
    #[key]
    pub branch_branches_id: BranchParentsId,
    #[unique]
    pub branch_id: BranchId,
    #[column(type = text)]
    pub parent: toasty::Json<Parent>,
    #[belongs_to(references = branch_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing)]
    pub branch: toasty::Deferred<Branch>,
}

impl BranchParents {
    pub async fn get(db: &mut dyn toasty::Executor, branch_id: &BranchId) -> Result<Option<BranchParents>, PVCSError> {
        Ok(BranchParents::filter_by_branch_id(branch_id).first().exec(db).await?)
    }
}
