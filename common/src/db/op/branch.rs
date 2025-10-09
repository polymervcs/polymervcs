use serde::{Deserialize, Serialize};

use crate::db::{branch::BranchId, onetomany::branchparents::Parent, user::UserId};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct BranchArgs {
    pub name: String,
    pub user_id: UserId,
    pub working_parent: Parent,
}
