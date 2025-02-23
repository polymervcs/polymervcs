pub mod branch;
pub mod commit;
pub mod findlocks;
pub mod lastupdated;
pub mod lock;
pub mod merge;

use std::collections::HashMap;

use native_db::transaction::RTransaction;

use crate::pvcserror::PVCSError;
use super::{branch::{Branch, BranchId, BranchKey}, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::{Ancestry, AncestryKey}, onetomany::{branchcommits::{BranchCommits, BranchCommitsKey}, branchparents::{BranchParents, BranchParentsKey, Parent}}};

pub fn get_branch_parent(r: &RTransaction, branch_id: &BranchId) -> Result<Option<BranchParents>, PVCSError> {
    Ok(r.get().secondary::<BranchParents>(BranchParentsKey::branch_id, branch_id)?)
}

pub fn get_child_branch(r: &RTransaction, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, PVCSError> {
    Ok(r.scan().secondary::<BranchParents>(BranchParentsKey::branch_id)?
        .start_with(&parent_branch.branch_id)?
        .filter_map(|bb| r.get().primary::<Branch>(bb.unwrap().branch_id).unwrap())
        .find(|child_branch| child_branch.name == child_branch_name)
    )
}

pub fn get_parent_branch(r: &RTransaction, branch: &Branch) -> Result<Option<Branch>, PVCSError> {
    let Some(branch_parent) = get_branch_parent(&r, &branch.branch_id)? else {
        return Ok(None);
    };
    
    Ok(match branch_parent.parent {
        Parent::Branch(branch_id) => r.get().primary::<Branch>(&branch_id)?,
        Parent::Commit(commit_id) => get_commit_branch(r, &commit_id)?,
    })
}

pub fn get_branch(r: &RTransaction, full_branch_name: &str) -> Result<Option<Branch>, PVCSError> {    
    let (_, branch_name) = full_branch_name.rsplit_once("/").unwrap_or(("", full_branch_name));
    for branch in r.scan().secondary::<Branch>(BranchKey::name)?.start_with(branch_name)?.filter_map(|b| b.ok()) {
        if full_branch_name == get_full_branch_name(r, &branch.branch_id)? {
            return Ok(Some(branch));
        }
    }

    Ok(None)
}

pub fn get_commit(r: &RTransaction, commit_id: &CommitId) -> Result<Commit, PVCSError> { 
    r.get().primary::<Commit>(commit_id)?.ok_or(PVCSError::FindError(format!("Commit with \"commit_id\" {:?} does not exist", commit_id)))
}

pub fn get_commit_branch(r: &RTransaction, commit_id: &CommitId) -> Result<Option<Branch>, PVCSError> { 
    let Some(branch_commit) = r.get().secondary::<BranchCommits>(BranchCommitsKey::commit_id, commit_id)? else {
        return Err(PVCSError::FindError(format!("BranchCommits with \"commit_id\" {} does not exist", commit_id.0.to_string())));
    };

    Ok(r.get().primary::<Branch>(branch_commit.branch_id)?)
}

pub fn get_parent_commit(r: &RTransaction, branch_id: &BranchId) -> Result<Option<Commit>, PVCSError> {
    let Some(parent) = get_branch_parent(r, &branch_id)? else {
        return Ok(None);
    };

    Ok(match parent.parent {
        Parent::Branch(_) => None,
        Parent::Commit(commit_id) => r.get().primary::<Commit>( commit_id)?
    })
}

pub fn get_full_branch_name(r: &RTransaction, branch_id: &BranchId) -> Result<String, PVCSError> {
    let Some(branch) = r.get().primary::<Branch>(branch_id)? else {
        return Err(PVCSError::FindError("Branch doesn't exist".to_owned()));
    };

    let Some(branch_parent) = get_branch_parent(r, &branch_id)? else {
        return Ok(branch.name.to_owned())
    };
    
    let parent_name = match branch_parent.parent {
        Parent::Branch(branch_id) => get_full_branch_name(r, &branch_id)?,
        Parent::Commit(commit_id) => {
            let Some(branch) = get_commit_branch(r, &commit_id)? else {
                return Err(PVCSError::FindError("Commit doesn't exist".to_owned()));
            };
            get_full_branch_name(r, &branch.branch_id)?
        },
    };

    
    Ok(format!("{}/{}", parent_name, branch.name))
}

pub fn get_committed_file_and_ancestry(r: &RTransaction, file_id: &FileId) -> Result<Option<(CommittedFile, Ancestry)>, PVCSError> {
    let Some(committed) = r.get().primary::<CommittedFile>(*file_id)? else {
        return Ok(None);
    };

    let Some(ancestry) = r.get().secondary::<Ancestry>(AncestryKey::parent_file_id, committed.file_id)? else {
        return Ok(None);
    };

    Ok(Some((committed, ancestry)))
} 

pub fn print_commit(r: &RTransaction, commit_id: &CommitId) -> Result<String, PVCSError> {
    let Some(commit) = r.get().primary::<Commit>(commit_id)? else {
        return Err(PVCSError::FindError("Commit doesn't exist".to_owned()));
    };

    Ok(format!("{}/{}", commit.commit_id.0.to_string(), commit.message))
}

pub fn get_latest_commit(r: &RTransaction, branch_id: &BranchId) -> Result<Option<Commit>, PVCSError> {
    Ok(r.scan().secondary::<BranchCommits>(BranchCommitsKey::branch_id)?
        .start_with(branch_id)?
        .filter_map(|bc| bc.ok())
        .filter_map(|bc| r.get().primary::<Commit>(bc.commit_id).ok())
        .filter_map(|c| c)
        .max_by_key(|c| c.creation_time.clone())
    )
}

pub fn get_all_file_entries(r: &RTransaction, file_entries: &mut HashMap<String, CommittedFile>, parent_file_id: &FileId, recurse: bool) -> Result<(), PVCSError> {
    let ancestries_scan = r.scan().secondary::<Ancestry>(AncestryKey::parent_file_id)?;
    let ancestries = ancestries_scan
        //.all()?
        .start_with(Some(parent_file_id))?
        .filter_map(|x| x.ok())
        .collect::<Vec<_>>();
        
    for ancestry in ancestries {
        let Some(file) = r.get().primary::<CommittedFile>(ancestry.child_file_id)? else {
            return Err(PVCSError::FindError(format!("Committed File {} does not exist", ancestry.child_file_id.0.to_string())));
        };

        match (&file.entry, recurse) {
            // (FileEntry::Directory, true) => {
            //     get_all_file_entries(r, file_entries, &file.file_id, recurse)?;
            //     let _ = file_entries.insert(ancestry.path.clone(), file);
            // },
            (_, _) => {
                let _ = file_entries.insert(ancestry.path.clone(), file);
            },
        };
    }

    Ok(())
}