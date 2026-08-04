use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::Parent}, path::FilePath}, pvcserror::PVCSError};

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

pub async fn merge(db: &mut dyn toasty::Executor, to_commit_id: &CommitId, from_branch_name: &String) -> Result<Vec<MergeConflict>, PVCSError> {
    let Some(to_commit) = Commit::get(db, to_commit_id).await? else {
        return Err(PVCSError::MergeError(format!("Commit {} not found", to_commit_id.0.to_string())));
    };

    let Some(to_branch) = BranchCommits::get_from_commit_id(db, &to_commit_id).await? else {
        return Err(PVCSError::MergeError(format!("Commit {} not found", to_commit_id.0.to_string())));
    };

    let Some(to_branch_parent_commit) = Commit::get_parent_from_branch_id(db, &to_branch.branch_id).await? else {
        return Err(PVCSError::MergeError(format!("Commit {} not found", to_commit_id.0.to_string())));
    };

    let Some(from_branch) = Branch::get_from_full_branch_name(db, &from_branch_name).await? else {
        return Err(PVCSError::MergeError(format!("Branch named {} not found", from_branch_name)));
    };

    let Some(from_branch_latest_commit) = from_branch.branch_id.get_latest_commit(db).await? else {
        return Err(PVCSError::MergeError(format!("Branch named {} not found", from_branch_name)));
    };

    // Find conflicting files
    // Start at the roots of the from, to, and common-ancestor commits and recursively work down

    let from = to_commit.root_file_id;
    let ancestor = to_branch_parent_commit.root_file_id;
    let to = from_branch_latest_commit.root_file_id;

    let conflicts = find_conflics(db, &from, &ancestor, &to).await?;
    Ok(conflicts)
}

async fn find_conflics(db: &mut dyn toasty::Executor, from: &FileId, ancestor: &FileId, to: &FileId) -> Result<Vec<MergeConflict>, PVCSError> {
    let mut conflicts  = vec![];

    let from_ancestries = populate_ancestries(db, &from).await?;
    let ancestor_ancestries = populate_ancestries(db, &ancestor).await?;
    let to_ancestries = populate_ancestries(db, &to).await?;

    for (from_path, from_ancestry) in from_ancestries {
        let Some(from_file) = CommittedFile::get(db, &from_ancestry.child_file_id).await? else { continue; };
        let FileEntry::File(from_blobs) = &from_file.entry.0 else { continue; };

        let Some(to_ancestry) = to_ancestries.get(&from_path) else { continue; };
        let Some(to_file) = CommittedFile::get(db, &to_ancestry.child_file_id).await? else { continue; };
        let FileEntry::File(to_blobs) = &to_file.entry.0 else { continue; };

        if let Some(ancestor_ancestry) = ancestor_ancestries.get(&from_path) {
            let Some(ancestor_file) = CommittedFile::get(db, &ancestor_ancestry.child_file_id).await? else { continue; };
            let FileEntry::File(ancestor_blobs) = &ancestor_file.entry.0 else { continue; };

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

async fn populate_ancestries(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<HashMap<String, Ancestry>, PVCSError> {
    let mut lookup = HashMap::new();
    let mut ancestries = vec![];
    Ancestry::get_decendents(db, &file_id, &mut ancestries, true).await?;
    for ancestry in ancestries {
        let Some(path) = FilePath::get(db, &ancestry.child_file_id).await? else {
            return Err(PVCSError::MergeError(format!("Ancestry with {:?} not found", &ancestry.child_file_id)));
        };
        lookup.insert(path.file_path, ancestry);
    }
    Ok(lookup)
}
