use std::{collections::{HashMap, HashSet}, env, fs, path::PathBuf};

use axum_typed_multipart::TryFromMultipart;
use native_db::{transaction::RTransaction, Database};
use serde::{Deserialize, Serialize};

use crate::{db::{blob::BlobId, branch::Branch, commit::{Commit, CommitId}, committedfile::{CommittedFile, CommittedFileKey}, file::{File, FileEntry, FileId}, manytomany::ancestries::{Ancestries, AncestriesKey}, repository::RepositoryId, to_bytes}, pvcserror::PVCSError};

use super::{get_all_file_entries, get_branch, get_commit_branch, get_latest_commit, get_parent_commit};

#[derive(Debug, Deserialize, Serialize, Clone, TryFromMultipart)]
pub struct MergeArgs {
    pub repository_id: RepositoryId,
    pub branch_name: String,
}

pub struct MergeConflict {
    pub from: FileId,
    pub ancestor: FileId,
    pub to: FileId,
}

pub fn merge(db: &Database, blob_path: &PathBuf, from_commit_id: &CommitId, to_branch_name: &String) -> Result<(), PVCSError> {
    let r = db.r_transaction()?;

    let Some(from_commit) = r.get().primary::<Commit>(from_commit_id)? else {
        return Err(PVCSError::FindError(format!("Commit {} does not exist", from_commit_id.0.to_string())));
    };

    let Some(from_branch) = get_commit_branch(&r, &from_commit_id)? else {
        return Err(PVCSError::FindError(format!("Commit {} does not exist", from_commit_id.0.to_string())));
    };

    let Some(from_branch_parent_commit) = get_parent_commit(&r, &from_branch.branch_id)? else {
        return Err(PVCSError::FindError(format!("Commit {} does not exist", from_commit_id.0.to_string())));
    };

    let Some(to_branch) = get_branch(&r, &to_branch_name)? else {
        return Err(PVCSError::FindError(format!("Branch named {} does not exist", to_branch_name)));
    };

    let Some(to_branch_latest_commit) = get_latest_commit(&r, &to_branch)? else {
        return Err(PVCSError::FindError(format!("Branch named {} does not exist", to_branch_name)));
    };

    // Find conflicting files
    // Start at the roots of the from, to, and common-ancestor commits and recursively work down
    let conflicts = find_conflics(&r,&from_commit.root_file_id, &from_branch_parent_commit.root_file_id, &to_branch_latest_commit.root_file_id)?;
    if conflicts.len() > 0 {
        return Err(PVCSError::MergeError("Merge Conflicts Found".to_owned()));
    };
    
    
    
    // write files from merge
    // for ancestry in r.scan().secondary::<Ancestries>(AncestriesKey::root_full_id)?.start_with(latest_commit.root_win_file_id) {
    //     let ancestry = ancestry.unwrap();
    //     let committed_file = r.get().primary::<CommittedFile>(ancestry.file_id)?.unwrap();
    //     let full_path = env::current_dir()?.join(ancestry.path);
    //     match committed_file.entry {
    //         FileEntry::File(bytes) => {
    //             let bytes = to_bytes(&bytes, blob_path)?;
    //             if let Some(parent) = full_path.parent() {
    //                 fs::create_dir_all(parent)?;
    //             }                
    //             fs::write(full_path, bytes)?;
    //         },
    //         FileEntry::Directory => {
    //             fs::create_dir_all(full_path)?; 
    //         },
    //     }
    // }    

    Ok(())
}

fn find_conflics(r: &RTransaction, from: &FileId, ancestor: &FileId, to: &FileId)
-> Result<Vec<MergeConflict>, PVCSError> {
    let mut conflicts  = vec![];
    
    let mut from_file_entries = HashMap::new();
    get_all_file_entries(r, &mut from_file_entries, from)?;
    
    let mut ancestor_file_entries = HashMap::new();
    get_all_file_entries(r, &mut ancestor_file_entries, ancestor)?;
    
    let mut to_file_entries = HashMap::new();
    get_all_file_entries(r, &mut to_file_entries, to)?;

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