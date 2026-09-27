use serde::{Deserialize, Serialize};

use crate::db::{branch::{Branch, BranchId}, commit::CommitId};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, toasty::Embed)]
pub enum Parent {
    // Both tuple fields would otherwise map to the same `{field}_inner` column.
    #[column(variant = "branch")]
    Branch(#[column("branch_id")] BranchId),
    #[column(variant = "commit")]
    Commit(#[column("commit_id")] CommitId),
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
    pub parent: Parent,
    #[belongs_to(references = branch_id)]
    #[serde(skip_serializing, default)]
    pub branch: toasty::Deferred<Branch>,
}
