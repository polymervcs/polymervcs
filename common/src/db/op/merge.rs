use std::collections::HashMap;

use native_db::transaction::RTransaction;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::Parent}}, pvcserror::PVCSError};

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

    let from = Ancestry::get(&r, &to_commit.root_file_id)?.unwrap();
    let ancestor = Ancestry::get(&r, &to_branch_parent_commit.root_file_id)?.unwrap();
    let to = Ancestry::get(&r, &from_branch_latest_commit.root_file_id)?.unwrap();
    let conflicts = find_conflics(&r, &from, &ancestor, &to)?;      
    Ok(conflicts)
}

fn find_conflics(db_r: &RTransaction, from: &Ancestry, ancestor: &Ancestry, to: &Ancestry)
-> Result<Vec<MergeConflict>, PVCSError> {
    let mut conflicts  = vec![];
    
    let mut from_ancestries = vec![];
    Ancestry::get_decendents(db_r, &from, &mut from_ancestries, true)?;
    let from_ancestries = from_ancestries.iter().map(|a| (a.path.clone(), a.clone())).collect::<HashMap<String, Ancestry>>();
    
    let mut ancestor_ancestries = vec![];
    Ancestry::get_decendents(db_r, &ancestor, &mut ancestor_ancestries, true)?;
    let ancestor_ancestries = ancestor_ancestries.iter().map(|a| (a.path.clone(), a.clone())).collect::<HashMap<String, Ancestry>>();
    
    let mut to_ancestries = vec![];
    Ancestry::get_decendents(db_r, &to, &mut to_ancestries, true)?;
    let to_ancestries = to_ancestries.iter().map(|a| (a.path.clone(), a.clone())).collect::<HashMap<String, Ancestry>>();

    for (from_path, from_ancestry) in from_ancestries {
        let Some(from_file) = CommittedFile::get(&db_r, &from_ancestry.file_id)? else { continue; };
        let FileEntry::File(from_blobs) = &from_file.entry else { continue; };

        let Some(to_ancestry) = to_ancestries.get(&from_path) else { continue; };
        let Some(to_file) = CommittedFile::get(&db_r, &to_ancestry.file_id)? else { continue; };
        let FileEntry::File(to_blobs) = &to_file.entry else { continue; };

        if let Some(ancestor_ancestry) = ancestor_ancestries.get(&from_path) {
            let Some(ancestor_file) = CommittedFile::get(&db_r, &ancestor_ancestry.file_id)? else { continue; };
            let FileEntry::File(ancestor_blobs) = &ancestor_file.entry else { continue; };
            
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