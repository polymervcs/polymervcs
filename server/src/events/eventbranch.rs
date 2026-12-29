use common::db::branch::{Branch, BranchId};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct EventBranch {
    pub id: BranchId,
    pub name: String,
    pub full_name: String,
}

impl EventBranch {
    pub(crate) async fn load(db: &mut dyn toasty::Executor, branch: Branch) -> Result<Self, anyhow::Error> {
        let full_name = branch.branch_id.get_full_branch_name(db).await?;
        Ok(Self { id: branch.branch_id, name: branch.name, full_name })
    }
}
