use std::collections::HashSet;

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

    pub(crate) async fn load_all(db: &mut dyn toasty::Executor, branch_ids: HashSet<BranchId>) -> Result<Vec<Self>, anyhow::Error> {
        let mut branches = vec![];
        for branch_id in branch_ids {
            let Some(branch) = Branch::filter_by_branch_id(branch_id).first().exec(db).await? else {
                return Err(anyhow::anyhow!("Branch {:?} does not exist", branch_id));
            };
            branches.push(Self::load(db, branch).await?);
        }
        branches.sort_by(|a, b| a.full_name.cmp(&b.full_name));

        Ok(branches)
    }
}
