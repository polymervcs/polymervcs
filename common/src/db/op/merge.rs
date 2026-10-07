use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::{BranchParents, Parent}}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct MergeArgs {
    pub commit_id: CommitId,
    pub working_parent: Option<Parent>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub struct MergeConflict {
    pub from: FileId,
    pub ancestor: FileId,
    pub to: FileId,
    pub resolved: bool,
}

pub async fn merge(db: &mut dyn toasty::Executor, to_commit_id: &CommitId, from_commit_id: &CommitId) -> Result<Vec<MergeConflict>, anyhow::Error> {
    if to_commit_id == from_commit_id {
        return Err(anyhow::anyhow!("Cannot merge commit into itself"));
    }

    let Some(to_commit) = Commit::filter_by_commit_id(to_commit_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Commit {} not found", to_commit_id.0.to_string()));
    };

    let Some(from_commit) = Commit::filter_by_commit_id(from_commit_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Commit {} not found", from_commit_id.0.to_string()));
    };

    let Some(ancestor_commit_id) = find_common_ancestor(db, to_commit_id, from_commit_id).await? else {
        return Err(anyhow::anyhow!("Commits {} and {} have no common ancestor", to_commit_id.0.to_string(), from_commit_id.0.to_string()));
    };

    if ancestor_commit_id == *from_commit_id {
        return Err(anyhow::anyhow!("Commit {} is already in the history of commit {}", from_commit_id.0.to_string(), to_commit_id.0.to_string()));
    }

    let Some(ancestor_commit) = Commit::filter_by_commit_id(&ancestor_commit_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Commit {} not found", ancestor_commit_id.0.to_string()));
    };

    // Find conflicting files
    // Start at the roots of the from, to, and common-ancestor commits and recursively work down

    let from = to_commit.root_file_id;
    let ancestor = ancestor_commit.root_file_id;
    let to = from_commit.root_file_id;

    find_conflics(db, &from, &ancestor, &to).await
}

async fn find_common_ancestor(db: &mut dyn toasty::Executor, a: &CommitId, b: &CommitId) -> Result<Option<CommitId>, anyhow::Error> {
    let a_lineage = find_lineage(db, a).await?;
    let b_lineage = find_lineage(db, b).await?;

    for (branch_id, b_commit_id) in &b_lineage {
        let Some((_, a_commit_id)) = a_lineage.iter().find(|(a_branch_id, _)| a_branch_id == branch_id) else { continue; };

        if let Some(commit_id) = std::cmp::min(a_commit_id, b_commit_id) {
            return Ok(Some(*commit_id));
        }
    }

    Ok(None)
}

async fn find_lineage(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Vec<(BranchId, Option<CommitId>)>, anyhow::Error> {
    let Some(branch) = Branch::get_from_commit_id(db, commit_id).await? else {
        return Err(anyhow::anyhow!("Commit {} not found", commit_id.0.to_string()));
    };

    let mut lineage = vec![(branch.branch_id, Some(*commit_id))];
    let mut branch_id = branch.branch_id;
    while let Some(branch_parent) = BranchParents::filter_by_branch_id(&branch_id).first().exec(db).await? {
        lineage.push(match branch_parent.parent {
            Parent::Branch(parent_branch_id) => (parent_branch_id, None),
            Parent::Commit(parent_commit_id) => {
                let Some(parent_branch) = Branch::get_from_commit_id(db, &parent_commit_id).await? else {
                    return Err(anyhow::anyhow!("Commit {} not found", parent_commit_id.0.to_string()));
                };
                (parent_branch.branch_id, Some(parent_commit_id))
            },
        });
        branch_id = lineage.last().unwrap().0;
    }

    Ok(lineage)
}

async fn find_conflics(db: &mut dyn toasty::Executor, from: &FileId, ancestor: &FileId, to: &FileId) -> Result<Vec<MergeConflict>, anyhow::Error> {
    let mut conflicts  = vec![];

    let from_ancestries = populate_ancestries(db, &from).await?;
    let ancestor_ancestries = populate_ancestries(db, &ancestor).await?;
    let to_ancestries = populate_ancestries(db, &to).await?;

    for (from_path, from_ancestry) in from_ancestries {
        let Ok(from_file) = from_ancestry.committed_file().exec(db).await else { continue; };
        let FileEntry::File(from_blobs) = &from_file.entry.0 else { continue; };

        let Some(to_ancestry) = to_ancestries.get(&from_path) else { continue; };
        let Ok(to_file) = to_ancestry.committed_file().exec(db).await else { continue; };
        let FileEntry::File(to_blobs) = &to_file.entry.0 else { continue; };

        if let Some(ancestor_ancestry) = ancestor_ancestries.get(&from_path) {
            let Ok(ancestor_file) = ancestor_ancestry.committed_file().exec(db).await else { continue; };
            let FileEntry::File(ancestor_blobs) = &ancestor_file.entry.0 else { continue; };

            // If all three are different, mark as conflict
            if from_blobs != ancestor_blobs && ancestor_blobs != to_blobs && to_blobs != from_blobs {
                conflicts.push(MergeConflict {
                    from: from_file.file_id,
                    ancestor: ancestor_file.file_id,
                    to: to_file.file_id,
                    resolved: false,
                });
            }
        // merge entry doesn't exist in LCA, so just check if it's different from base
        } else if to_blobs != from_blobs {
            conflicts.push(MergeConflict {
                from: from_file.file_id,
                ancestor: to_file.file_id,
                to: to_file.file_id,
                resolved: false,
            });
        }
    }

    Ok(conflicts)
}

async fn populate_ancestries(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<HashMap<String, Ancestry>, anyhow::Error> {
    let mut lookup = HashMap::new();
    let mut ancestries = vec![];
    Ancestry::get_decendents(db, &file_id, &mut ancestries, true).await?;
    for ancestry in ancestries {
        let path = ancestry.file_path().exec(db).await?;
        lookup.insert(path.path, ancestry);
    }
    Ok(lookup)
}
