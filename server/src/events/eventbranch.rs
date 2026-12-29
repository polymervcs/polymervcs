use common::db::branch::BranchId;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct EventBranch {
    pub id: BranchId,
    pub name: String,
    pub full_name: String,
}
