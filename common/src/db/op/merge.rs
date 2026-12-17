use std::collections::{BinaryHeap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{commit::{Commit, CommitId}, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, paths::{RepoPath, name_key}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct MergeArgs {
    pub commit_id: CommitId,
    pub working_parent: Option<Parent>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub struct MergeConflict {
    #[serde(default)]
    pub path: RepoPath,
    pub from: FileId,
    pub ancestor: FileId,
    pub to: FileId,
    // Which side of the merge to keep, once the user has picked one
    pub resolution: Option<ConflictResolution>,
    pub kind: ConflictKind,
}

// What a conflict's two sides disagree on
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, toasty::Embed)]
pub enum ConflictKind {
    // Both sides have a file at the path, with different contents
    Contents,
    // The incoming side adds the path, which some systems read as the same name as `workspace_path`, kept by the workspace's
    // side in the same folder (see paths::name_key). Only one of the two can be kept, and `from` is the workspace's file
    // or folder at `workspace_path`.
    SameName { workspace_path: RepoPath },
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
    pub path: RepoPath,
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
        return Err(anyhow::anyhow!("Commit {} not found", to_commit_id.0));
    };

    let Some(from_commit) = Commit::filter_by_commit_id(from_commit_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Commit {} not found", from_commit_id.0));
    };

    let Some(ancestor_commit_id) = find_common_ancestor(db, to_commit_id, from_commit_id).await? else {
        return Err(anyhow::anyhow!("Commits {} and {} have no common ancestor", to_commit_id.0, from_commit_id.0));
    };

    if ancestor_commit_id == *from_commit_id {
        return Err(anyhow::anyhow!("Commit {} is already in the history of commit {}", from_commit_id.0, to_commit_id.0));
    }

    let Some(ancestor_commit) = Commit::filter_by_commit_id(ancestor_commit_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Commit {} not found", ancestor_commit_id.0));
    };

    // Find conflicting files
    // Start at the roots of the from, to, and common-ancestor commits and recursively work down

    let from = to_commit.root_file_id;
    let ancestor = ancestor_commit.root_file_id;
    let to = from_commit.root_file_id;

    let from_ancestries = populate_ancestries(db, &from).await?;
    let ancestor_ancestries = populate_ancestries(db, &ancestor).await?;
    let to_ancestries = populate_ancestries(db, &to).await?;

    let mut conflicts = find_conflics(db, &from_ancestries, &ancestor_ancestries, &to_ancestries).await?;
    let mut clean_files = find_clean_files(db, &from_ancestries, &ancestor_ancestries, &to_ancestries).await?;
    conflicts.extend(find_same_names(&from_ancestries, &mut clean_files));
    conflicts.sort_by(|a, b| a.path.cmp(&b.path));

    Ok((conflicts, clean_files))
}

async fn find_common_ancestor(db: &mut dyn toasty::Executor, a: &CommitId, b: &CommitId) -> Result<Option<CommitId>, anyhow::Error> {
    const FROM_A: u8 = 1;
    const FROM_B: u8 = 2;

    let mut reached_from = HashMap::from([(*a, FROM_A), (*b, FROM_B)]);
    let mut to_visit = BinaryHeap::from([*a, *b]);
    while let Some(commit_id) = to_visit.pop() {
        #[expect(clippy::indexing_slicing, reason = "a commit is put in reached_from before it's put in to_visit")]
        let sides = reached_from[&commit_id];
        if sides == FROM_A | FROM_B {
            return Ok(Some(commit_id));
        }

        let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
            return Err(anyhow::anyhow!("Commit {} not found", commit_id.0));
        };

        for next_commit_id in [commit.parent_commit_id, commit.merge_from_commit_id].into_iter().flatten() {
            let next_sides = reached_from.entry(next_commit_id).or_insert_with(|| {
                to_visit.push(next_commit_id);
                0
            });
            *next_sides |= sides;
        }
    }

    Ok(None)
}

async fn find_conflics(db: &mut dyn toasty::Executor, from_ancestries: &HashMap<RepoPath, Ancestry>, ancestor_ancestries: &HashMap<RepoPath, Ancestry>, to_ancestries: &HashMap<RepoPath, Ancestry>) -> Result<Vec<MergeConflict>, anyhow::Error> {
    let mut conflicts  = vec![];

    for (from_path, from_ancestry) in from_ancestries {
        let Ok(from_file) = from_ancestry.committed_file().exec(db).await else { continue; };
        let FileEntry::File(from_blobs) = &from_file.entry.0 else { continue; };

        let Some(to_ancestry) = to_ancestries.get(from_path) else { continue; };
        let Ok(to_file) = to_ancestry.committed_file().exec(db).await else { continue; };
        let FileEntry::File(to_blobs) = &to_file.entry.0 else { continue; };

        let ancestor_file = match ancestor_ancestries.get(from_path) {
            Some(ancestor_ancestry) => {
                let Ok(ancestor_file) = ancestor_ancestry.committed_file().exec(db).await else { continue; };
                Some(ancestor_file)
            },
            None => None,
        };

        if let Some(ancestor_file) = &ancestor_file && let FileEntry::File(ancestor_blobs) = &ancestor_file.entry.0 {
            // If all three are different, mark as conflict
            if from_blobs != ancestor_blobs && ancestor_blobs != to_blobs && to_blobs != from_blobs {
                conflicts.push(MergeConflict {
                    path: from_path.clone(),
                    from: from_file.file_id,
                    ancestor: ancestor_file.file_id,
                    to: to_file.file_id,
                    resolution: None,
                    kind: ConflictKind::Contents,
                });
            }
        // No file there in the common ancestor (nothing, or a folder), so both sides made it: they conflict if they differ
        } else if to_blobs != from_blobs {
            conflicts.push(MergeConflict {
                path: from_path.clone(),
                from: from_file.file_id,
                ancestor: to_file.file_id,
                to: to_file.file_id,
                resolution: None,
                kind: ConflictKind::Contents,
            });
        }
    }

    Ok(conflicts)
}

// The changes `to` made since the common ancestor where `from` left the path as it was, so the merge can take them as is.
// Paths both sides changed are left to find_conflics.
async fn find_clean_files(db: &mut dyn toasty::Executor, from_ancestries: &HashMap<RepoPath, Ancestry>, ancestor_ancestries: &HashMap<RepoPath, Ancestry>, to_ancestries: &HashMap<RepoPath, Ancestry>) -> Result<Vec<MergeFile>, anyhow::Error> {
    let mut clean_files = vec![];
    let mut folders_to_files = HashSet::new();
    let mut blocks_adds = HashMap::new();

    for (to_path, to_ancestry) in to_ancestries {
        match (ancestor_ancestries.get(to_path), from_ancestries.get(to_path)) {
            // Added, unless `from` has no folder for it to go in
            (None, None) => {
                let mut blocked = false;
                for parent_path in to_path.parent_paths() {
                    let blocks = match blocks_adds.get(parent_path) {
                        Some(blocks) => *blocks,
                        None => {
                            let blocks = blocks_adds_under(db, parent_path, from_ancestries, ancestor_ancestries).await?;
                            blocks_adds.insert(parent_path, blocks);
                            blocks
                        },
                    };
                    if blocks {
                        blocked = true;
                        break;
                    }
                }
                if blocked { continue; }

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

                if ancestor_entry.is_dir() && !to_entry.is_dir() {
                    folders_to_files.insert(to_path.names());
                }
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

    // A folder delete isn't clean while `from` has something in it that isn't also being deleted, and nor is changing
    // the folder into a file, which deletes what's in it too
    let deleted_paths = deletes.iter().map(|delete| delete.path.names()).collect::<HashSet<_>>();
    let has_kept_under = from_ancestries.keys()
        .filter(|from_path| !deleted_paths.contains(from_path.names()))
        .flat_map(|from_path| from_path.parent_paths())
        .collect::<HashSet<_>>();
    clean_files.retain(|clean_file| !(folders_to_files.contains(clean_file.path.names()) && has_kept_under.contains(clean_file.path.names())));
    clean_files.extend(deletes.into_iter().filter(|delete| !has_kept_under.contains(delete.path.names())));

    clean_files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(clean_files)
}

// Clean adds that some systems would read as the same name as one the workspace's side keeps in the same folder, which
// can't both be in the merge commit (the server refuses it). Each is a conflict instead, at the added path, and comes
// out of the clean files with everything in it. Only adds bring in names the workspace's side doesn't have, and no
// commit holds two such names, so the incoming side's own names can't clash with each other.
fn find_same_names(from_ancestries: &HashMap<RepoPath, Ancestry>, clean_files: &mut Vec<MergeFile>) -> Vec<MergeConflict> {
    let deleted_paths = clean_files.iter()
        .filter(|clean_file| matches!(clean_file.merge_file_type, MergeFileType::Delete { .. }))
        .map(|clean_file| clean_file.path.clone())
        .collect::<Vec<_>>();
    let kept_names = from_ancestries.iter()
        .filter(|(from_path, _)| !deleted_paths.iter().any(|deleted_path| from_path.is_at_or_under(deleted_path)))
        .filter_map(|(from_path, from_ancestry)| Some((same_name_key(from_path)?, (from_path, from_ancestry.child_file_id))))
        .collect::<HashMap<_, _>>();

    // What's in an added folder is never in a folder the workspace's side has, so only the folder itself can clash
    let mut conflicts = vec![];
    for clean_file in clean_files.iter() {
        let MergeFileType::Add { added_file_id } = clean_file.merge_file_type else { continue; };
        let Some((workspace_path, workspace_file_id)) = same_name_key(&clean_file.path).and_then(|key| kept_names.get(&key)) else { continue; };
        conflicts.push(MergeConflict {
            path: clean_file.path.clone(),
            from: *workspace_file_id,
            // Like a file both sides added, there's no common ancestor
            ancestor: added_file_id,
            to: added_file_id,
            resolution: None,
            kind: ConflictKind::SameName { workspace_path: (*workspace_path).clone() },
        });
    }

    clean_files.retain(|clean_file| !conflicts.iter().any(|conflict| clean_file.path.is_at_or_under(&conflict.path)));
    conflicts
}

// The path with its own name as paths::name_key gives it, so two paths have the same key when some system reads them as
// one. The root has no name.
fn same_name_key(path: &RepoPath) -> Option<RepoPath> {
    Some(path.with_name(name_key(path.name()?)))
}

// Whether `to` can't add anything under the path, since `from` has no folder there: `from` deleted the folder, or has
// a file there of its own. A file `from` left as it was is fine, since `to` changing it into a folder is clean too.
async fn blocks_adds_under(db: &mut dyn toasty::Executor, path: &[String], from_ancestries: &HashMap<RepoPath, Ancestry>, ancestor_ancestries: &HashMap<RepoPath, Ancestry>) -> Result<bool, anyhow::Error> {
    let Some(from_ancestry) = from_ancestries.get(path) else {
        return Ok(ancestor_ancestries.contains_key(path));
    };
    let from_entry = get_entry(db, from_ancestry).await?;
    if from_entry.is_dir() {
        return Ok(false);
    }
    let Some(ancestor_ancestry) = ancestor_ancestries.get(path) else {
        return Ok(true);
    };
    Ok(from_ancestry.child_file_id != ancestor_ancestry.child_file_id && from_entry != get_entry(db, ancestor_ancestry).await?)
}

async fn get_entry(db: &mut dyn toasty::Executor, ancestry: &Ancestry) -> Result<FileEntry, anyhow::Error> {
    Ok(ancestry.committed_file().exec(db).await?.entry.0)
}

async fn populate_ancestries(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<HashMap<RepoPath, Ancestry>, anyhow::Error> {
    let mut lookup = HashMap::new();
    let mut ancestries = vec![];
    Ancestry::get_decendents(db, file_id, &mut ancestries).await?;
    for ancestry in ancestries {
        let path = ancestry.committed_file().exec(db).await?.path;
        lookup.insert(path, ancestry);
    }
    Ok(lookup)
}
