use std::collections::HashMap;

use native_db::transaction::RTransaction;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, commit::{Commit, CommitId}, file::{FileEntry, FileId}, onetomany::{branchcommits::BranchCommits, branchparents::Parent}}, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct MergeArgs {
    pub branch_name: String,
    pub working_parent: Option<Parent>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct MergeConflict {
    pub from: FileId,
    pub ancestor: FileId,
    pub to: FileId,
}

pub fn merge(r: &RTransaction, to_commit_id: &CommitId, from_branch_name: &String) -> Result<Vec<MergeConflict>, PVCSError> {    
    let Some(to_commit) = r.get().primary::<Commit>(to_commit_id)? else {
        return Err(PVCSError::FindError(format!("Commit {} does not exist", to_commit_id.0.to_string())));
    };

    let Some(to_branch) = BranchCommits::get_from_commit_id(r, &to_commit_id)? else {
        return Err(PVCSError::FindError(format!("Commit {} does not exist", to_commit_id.0.to_string())));
    };

    let Some(to_branch_parent_commit) = Commit::get_parent_from_branch_id(r, &to_branch.branch_id)? else {
        return Err(PVCSError::FindError(format!("Commit {} does not exist", to_commit_id.0.to_string())));
    };

    let Some(from_branch) = Branch::get_from_full_branch_name(r, &from_branch_name)? else {
        return Err(PVCSError::FindError(format!("Branch named {} does not exist", from_branch_name)));
    };

    let Some(from_branch_latest_commit) = &from_branch.branch_id.get_latest_commit(r)? else {
        return Err(PVCSError::FindError(format!("Branch named {} does not exist", from_branch_name)));
    };

    // Find conflicting files
    // Start at the roots of the from, to, and common-ancestor commits and recursively work down
    let conflicts = find_conflics(&r, &to_commit.root_file_id, &to_branch_parent_commit.root_file_id, &from_branch_latest_commit.root_file_id)?;      
    Ok(conflicts)
}

fn find_conflics(r: &RTransaction, from: &FileId, ancestor: &FileId, to: &FileId)
-> Result<Vec<MergeConflict>, PVCSError> {
    let mut conflicts  = vec![];
    
    let mut from_file_entries = HashMap::new();
    from.get_all_file_entries(r, &mut from_file_entries, true)?;
    
    let mut ancestor_file_entries = HashMap::new();
    ancestor.get_all_file_entries(r, &mut ancestor_file_entries, true)?;
    
    let mut to_file_entries = HashMap::new();
    to.get_all_file_entries(r, &mut to_file_entries, true)?;

    for (from_path, from_file) in from_file_entries {
        let FileEntry::File(from_blobs) = &from_file.entry else {
            continue;
        };
        
        let Some(to_file) = to_file_entries.get(&from_path) else {
            continue;  
        };

        let FileEntry::File(to_blobs) = &to_file.entry else {
            continue;
        };

        if let Some(ancestor_file) = ancestor_file_entries.get(&from_path) {
            let FileEntry::File(ancestor_blobs) = &ancestor_file.entry else {
                continue;
            };
            
            // If all three are different, mark as conflict
            if from_blobs != ancestor_blobs && ancestor_blobs != to_blobs && to_blobs != from_blobs {
                conflicts.push(MergeConflict {
                    from: from_file.file_id,
                    ancestor: ancestor_file.file_id,
                    to: to_file.file_id,
                });
            }
        // merge entry doesn't exist in LCA, so just check if it's different from base
        } else if to_blobs != from_blobs {
            conflicts.push(MergeConflict {
                from: from_file.file_id,
                ancestor: to_file.file_id,
                to: to_file.file_id,
            });
        }
    }

    Ok(conflicts)
}