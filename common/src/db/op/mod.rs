use native_db::transaction::RTransaction;

use crate::vcerror::VCError;

use super::{branch::Branch, onetomany::branchbranches::{BranchBranches, BranchBranchesKey}};

pub mod branch;
pub mod commit;
pub mod create;
pub mod open;
pub mod createdefaults;
pub mod refreshpending;
pub mod reset;
pub mod status;

pub fn get_child_branch(r: &RTransaction, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, VCError> {
    Ok(r.scan().secondary::<BranchBranches>(BranchBranchesKey::get_secondary_parent_branch_id)?
    .start_with(parent_branch.branch_id.0)
        .filter_map(|bb| r.get().primary::<Branch>(bb.branch_id.0).unwrap())
        .find(|child_branch| child_branch.name == child_branch_name)
    )
}