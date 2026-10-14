use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, file::{FileEntry, FileId}, filepath::FilePath, manytomany::ancestry::Ancestry, onetomany::branchparents::{BranchParents, Parent}}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct MergeArgs {
    pub commit_id: CommitId,
    pub working_parent: Option<Parent>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub struct MergeConflict {
    #[serde(default)]
    pub path: String,
    pub from: FileId,
    pub ancestor: FileId,
    pub to: FileId,
    // Which side of the merge to keep, once the user has picked one
    pub resolution: Option<ConflictResolution>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy, toasty::Embed)]
pub enum ConflictResolution {
    KeepIncoming,
    KeepWorkspace,
    Merged,
}

// A change from the commit being merged that doesn't conflict, so the merge can take it as is
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub struct MergeFile {
    pub path: String,
    pub merge_file_type: MergeFileType,
    pub is_dir: bool,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub enum MergeFileType {
    Add { added_file_id: FileId },
    Changed { changed_file_id: FileId },
    Delete { delete_file_id: FileId },
}

pub async fn merge(db: &mut dyn toasty::Executor, to_commit_id: &CommitId, from_commit_id: &CommitId) -> Result<(Vec<MergeConflict>, Vec<MergeFile>), anyhow::Error> {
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

    let from_ancestries = populate_ancestries(db, &from).await?;
    let ancestor_ancestries = populate_ancestries(db, &ancestor).await?;
    let to_ancestries = populate_ancestries(db, &to).await?;

    let conflicts = find_conflics(db, &from_ancestries, &ancestor_ancestries, &to_ancestries).await?;
    let clean_files = find_clean_files(db, &from_ancestries, &ancestor_ancestries, &to_ancestries).await?;

    Ok((conflicts, clean_files))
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

async fn find_conflics(db: &mut dyn toasty::Executor, from_ancestries: &HashMap<String, Ancestry>, ancestor_ancestries: &HashMap<String, Ancestry>, to_ancestries: &HashMap<String, Ancestry>) -> Result<Vec<MergeConflict>, anyhow::Error> {
    let mut conflicts  = vec![];

    for (from_path, from_ancestry) in from_ancestries {
        let Ok(from_file) = from_ancestry.committed_file().exec(db).await else { continue; };
        let FileEntry::File(from_blobs) = &from_file.entry.0 else { continue; };

        let Some(to_ancestry) = to_ancestries.get(from_path) else { continue; };
        let Ok(to_file) = to_ancestry.committed_file().exec(db).await else { continue; };
        let FileEntry::File(to_blobs) = &to_file.entry.0 else { continue; };

        if let Some(ancestor_ancestry) = ancestor_ancestries.get(from_path) {
            let Ok(ancestor_file) = ancestor_ancestry.committed_file().exec(db).await else { continue; };
            let FileEntry::File(ancestor_blobs) = &ancestor_file.entry.0 else { continue; };

            // If all three are different, mark as conflict
            if from_blobs != ancestor_blobs && ancestor_blobs != to_blobs && to_blobs != from_blobs {
                conflicts.push(MergeConflict {
                    path: from_path.clone(),
                    from: from_file.file_id,
                    ancestor: ancestor_file.file_id,
                    to: to_file.file_id,
                    resolution: None,
                });
            }
        // merge entry doesn't exist in LCA, so just check if it's different from base
        } else if to_blobs != from_blobs {
            conflicts.push(MergeConflict {
                path: from_path.clone(),
                from: from_file.file_id,
                ancestor: to_file.file_id,
                to: to_file.file_id,
                resolution: None,
            });
        }
    }

    conflicts.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(conflicts)
}

// The changes `to` made since the common ancestor where `from` left the path as it was, so the merge can take them as is.
// Paths both sides changed are left to find_conflics.
async fn find_clean_files(db: &mut dyn toasty::Executor, from_ancestries: &HashMap<String, Ancestry>, ancestor_ancestries: &HashMap<String, Ancestry>, to_ancestries: &HashMap<String, Ancestry>) -> Result<Vec<MergeFile>, anyhow::Error> {
    let mut clean_files = vec![];

    for (to_path, to_ancestry) in to_ancestries {
        match (ancestor_ancestries.get(to_path), from_ancestries.get(to_path)) {
            // Added, unless it's in a folder `from` deleted
            (None, None) => {
                if FilePath::parent_paths(to_path).any(|parent_path| ancestor_ancestries.contains_key(parent_path) && !from_ancestries.contains_key(parent_path)) { continue; }

                let to_entry = get_entry(db, to_ancestry).await?;
                clean_files.push(MergeFile {
                    path: to_path.clone(),
                    merge_file_type: MergeFileType::Add { added_file_id: to_ancestry.child_file_id },
                    is_dir: to_entry.is_dir(),
                });
            },
            (Some(ancestor_ancestry), Some(from_ancestry)) => {
                // Unchanged files and directories keep their FileId
                if to_ancestry.child_file_id == ancestor_ancestry.child_file_id { continue; }

                // A directory gets a new FileId when anything in it changes, but those changes are listed on their own
                let to_entry = get_entry(db, to_ancestry).await?;
                let ancestor_entry = get_entry(db, ancestor_ancestry).await?;
                if to_entry == ancestor_entry { continue; }

                if from_ancestry.child_file_id != ancestor_ancestry.child_file_id && get_entry(db, from_ancestry).await? != ancestor_entry { continue; }

                clean_files.push(MergeFile {
                    path: to_path.clone(),
                    merge_file_type: MergeFileType::Changed { changed_file_id: to_ancestry.child_file_id },
                    is_dir: to_entry.is_dir(),
                });
            },
            // Added by both, or deleted by `from`
            _ => (),
        }
    }

    let mut deletes = vec![];
    for (ancestor_path, ancestor_ancestry) in ancestor_ancestries {
        if to_ancestries.contains_key(ancestor_path) { continue; }
        let Some(from_ancestry) = from_ancestries.get(ancestor_path) else { continue; };

        let ancestor_entry = get_entry(db, ancestor_ancestry).await?;
        if from_ancestry.child_file_id != ancestor_ancestry.child_file_id && get_entry(db, from_ancestry).await? != ancestor_entry { continue; }

        deletes.push(MergeFile {
            path: ancestor_path.clone(),
            merge_file_type: MergeFileType::Delete { delete_file_id: from_ancestry.child_file_id },
            is_dir: ancestor_entry.is_dir(),
        });
    }

    // A folder delete isn't clean while `from` has something in it that isn't also being deleted
    let deleted_paths = deletes.iter().map(|delete| delete.path.as_str()).collect::<HashSet<_>>();
    let has_kept_under = from_ancestries.keys()
        .filter(|from_path| !deleted_paths.contains(from_path.as_str()))
        .flat_map(|from_path| FilePath::parent_paths(from_path))
        .collect::<HashSet<_>>();
    clean_files.extend(deletes.into_iter().filter(|delete| !has_kept_under.contains(delete.path.as_str())));

    clean_files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(clean_files)
}

async fn get_entry(db: &mut dyn toasty::Executor, ancestry: &Ancestry) -> Result<FileEntry, anyhow::Error> {
    Ok(ancestry.committed_file().exec(db).await?.entry.0)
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
