use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::db::{branch::{Branch, BranchId}, commit::CommitId};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, toasty::Embed)]
pub enum Parent {
    #[column(variant = "branch")]
    Branch(BranchId),
    #[column(variant = "commit")]
    Commit(CommitId),
}

impl Default for Parent {
    fn default() -> Self {
        Parent::Branch(BranchId::default())
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct BranchParents {
    #[key]
    pub branch_id: BranchId,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[column(type = text)]
    pub parent: toasty::Json<Parent>,
    #[belongs_to(references = branch_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing, default)]
    pub branch: toasty::Deferred<Branch>,
}
