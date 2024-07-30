use serde::{Deserialize, Serialize};

use crate::db::branch::BranchId;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct BranchArgs {
    pub name: String,
    pub working_branch_id: BranchId,
}
