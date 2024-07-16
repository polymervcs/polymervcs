pub mod branch;
pub mod commit;
pub mod findbranches;
pub mod findlocks;
pub mod lastupdated;
pub mod lock;
pub mod merge;

use std::collections::HashMap;

use native_db::transaction::RTransaction;

use crate::pvcserror::PVCSError;
use super::{blob::BlobId, branch::{Branch, BranchId, BranchKey}, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{FileEntry, FileId}, lock::Lock, manytomany::ancestries::{self, Ancestries, AncestriesKey}, onetomany::{branchcommits::{BranchCommits, BranchCommitsKey}, branchparents::{BranchParents, BranchParentsKey}, repositorylocks::{RepositoryLocks, RepositoryLocksKey}}, repository::RepositoryId};

pub fn get_child_branch(r: &RTransaction, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, PVCSError> {
    Ok(r.scan().secondary::<BranchParents>(BranchParentsKey::branch_id)?
        .start_with(&parent_branch.branch_id)
        .filter_map(|bb| r.get().primary::<Branch>(bb.unwrap().branch_id).unwrap())
        .find(|child_branch| child_branch.name == child_branch_name)
    )
}

pub fn get_branch(r: &RTransaction, full_branch_name: &str) -> Result<Option<Branch>, PVCSError> {    
    let (_, branch_name) = full_branch_name.rsplit_once("/").unwrap_or(("", full_branch_name));
    for branch in r.scan().secondary::<Branch>(BranchKey::name)?.start_with(branch_name) {
        let branch = branch.unwrap();
        if full_branch_name == get_full_branch_name(r, &branch.branch_id)? {
            return Ok(Some(branch));
        }
    }

    Ok(None)
}

pub fn get_commit_branch(r: &RTransaction, commit_id: &CommitId) -> Result<Option<Branch>, PVCSError> { 
    let Some(branch_commit) = r.get().secondary::<BranchCommits>(BranchCommitsKey::commit_id, commit_id)? else {
        return Err(PVCSError::FindError(format!("BranchCommits with \"commit_id\" {} does not exist", commit_id.0.to_string())));
    };

    Ok(r.get().primary::<Branch>(branch_commit.branch_id)?)
}

pub fn get_parent_commit(r: &RTransaction, branch_id: &BranchId) -> Result<Option<Commit>, PVCSError> {
    let Some(branch_commit) = r.get().secondary::<BranchParents>(BranchParentsKey::branch_id, branch_id)? else {
        return Err(PVCSError::FindError(format!("BranchParent with \"branch_id\" {} does not exist", branch_id.0.to_string() )));
    };

    Ok(r.get().primary::<Commit>( branch_commit.parent_commit_id)?)    
}

pub fn get_full_branch_name(r: &RTransaction, branch_id: &BranchId) -> Result<String, PVCSError> {
    let Some(branch) = r.get().primary::<Branch>(branch_id)? else {
        return Err(PVCSError::FindError("Branch doesn't exist".to_owned()));
    };

    let name = if let Some(bb) = r.get().secondary::<BranchParents>(BranchParentsKey::branch_id, branch_id)? {
        let Some(parent_branch) = r.get().secondary::<BranchCommits>(BranchCommitsKey::commit_id, bb.parent_commit_id)? else {
            return Err(PVCSError::FindError(format!("BranchCommit with commit id {} doesn't exist", bb.parent_commit_id.0.to_string())));
        };
        
        let parent_name = get_full_branch_name(r, &parent_branch.branch_id)?;
        format!("{}/{}", parent_name, branch.name)
    } else {
        branch.name.to_owned()
    };

    Ok(name)
}

pub fn get_latest_commit(r: &RTransaction, branch: &Branch) -> Result<Option<Commit>, PVCSError> {
    Ok(r.scan().secondary::<BranchCommits>(BranchCommitsKey::branch_id)?
        .start_with(&branch.branch_id)
        .filter_map(|bc| r.get().primary::<Commit>(bc.unwrap().commit_id).unwrap())
        .max_by_key(|c| c.creation_time)
    )
}

pub fn get_lock(r: &RTransaction, repository_id: &RepositoryId, file_path: &String) -> Result<Option<Lock>, PVCSError> {
    Ok(r.scan().secondary::<RepositoryLocks>(RepositoryLocksKey::repository_id)?
        .start_with(*repository_id)
        .filter_map(|rl| r.get().primary::<Lock>(rl.unwrap().lock_id).unwrap())
        .find(|l| l.file_path == *file_path)
    )
}

pub fn get_all_file_entries(r: &RTransaction, file_entries: &mut HashMap<String, Vec<BlobId>>, root_file_id: &FileId) -> Result<(), PVCSError> {
    let ancestries_scan = r.scan().secondary::<Ancestries>(AncestriesKey::parent_file_id)?;
    let ancestries = ancestries_scan
        .start_with(*root_file_id)
        .filter_map(|x| x.ok());
        
    for ancestry in ancestries {
        let Some(file) = r.get().primary::<CommittedFile>(ancestry.file_id)? else {
            return Err(PVCSError::FindError(format!("Committed File {} does not exist", ancestry.file_id.0.to_string())));
        };

        match file.entry {
            FileEntry::File(blob_list) => {
                let _ = file_entries.insert(ancestry.path.clone(), blob_list);
            },
            FileEntry::Directory => {
                 get_all_file_entries(r, file_entries, &file.file_id)?;
            }
        };
    }

    Ok(())
}
