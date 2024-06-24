pub mod branch;
pub mod commit;
pub mod create;
pub mod findbranches;
pub mod findlocks;
pub mod lock;
pub mod loginuser;
pub mod merge;
pub mod open;
pub mod refreshpending;
pub mod registeruser;
pub mod reset;
pub mod status;
pub mod switch;

use argon2::{password_hash::{rand_core::OsRng, PasswordHasher, SaltString}, Argon2 };
use native_db::transaction::RTransaction;

use crate::vcerror::VCError;
use super::{branch::{Branch, BranchId, BranchKey}, commit::Commit, lock::Lock, onetomany::{branchbranches::{BranchBranches, BranchBranchesKey}, branchcommits::{BranchCommits, BranchCommitsKey}, repositorylocks::{RepositoryLocks, RepositoryLocksKey}}, repository::RepositoryId};

pub fn get_child_branch(r: &RTransaction, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, VCError> {
    Ok(r.scan().secondary::<BranchBranches>(BranchBranchesKey::get_secondary_parent_branch_id)?
        .start_with(parent_branch.branch_id.0)
        .filter_map(|bb| r.get().primary::<Branch>(bb.branch_id.0).unwrap())
        .find(|child_branch| child_branch.name == child_branch_name)
    )
}

pub fn get_branch(r: &RTransaction, full_branch_name: &str) -> Result<Option<Branch>, VCError> {    
    let (_, branch_name) = full_branch_name.rsplit_once("/").unwrap_or(("", full_branch_name));
    for branch in r.scan().secondary::<Branch>(BranchKey::get_secondary_key_name)?.start_with(branch_name) {
        if full_branch_name == get_full_branch_name(r, &branch.branch_id)? {
            return Ok(Some(branch));
        }
    }

    Ok(None)
}

pub fn get_full_branch_name(r: &RTransaction, branch_id: &BranchId) -> Result<String, VCError> {
    let Some(branch) = r.get().primary::<Branch>(branch_id.0)? else {
        return Err(VCError::CommitError("Branch doesn't exist".to_owned()));
    };

    return if let Some(bb) = r.get().secondary::<BranchBranches>(BranchBranchesKey::get_secondary_branch_id, branch_id.0)? {
        let parent_name = get_full_branch_name(r, &bb.parent_branch_id)?;
        Ok(format!("{}/{}", parent_name, branch.name))
    } else {
        Ok(branch.name.to_owned())
    }    
}

pub fn get_latest_commit(r: &RTransaction, branch: &Branch) -> Result<Option<Commit>, VCError> {
    Ok(r.scan().secondary::<BranchCommits>(BranchCommitsKey::get_secondary_key_branch_id)?
        .start_with(branch.branch_id.0)
        .filter_map(|bc| r.get().primary::<Commit>(bc.commit_id.0).unwrap())
        .max_by_key(|c| c.creation_time)
    )
}

pub fn get_lock(r: RTransaction, repository_id: &RepositoryId, file_path: &String) -> Result<Option<Lock>, VCError> {
    Ok(r.scan().secondary::<RepositoryLocks>(RepositoryLocksKey::get_secondary_key_repository_id)?
        .start_with(repository_id.0)
        .filter_map(|rl| r.get().primary::<Lock>(rl.lock_id.0).unwrap())
        .find(|l| l.file_path == *file_path)
    )
}

pub fn hash(password: &[u8]) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(password, &salt).unwrap().to_string()
}
