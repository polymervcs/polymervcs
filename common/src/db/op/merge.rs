use std::{env, fs, path::PathBuf};

use axum_typed_multipart::TryFromMultipart;
use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{committedfile::CommittedFile, file::FileEntry, manytomany::ancestries::{Ancestries, AncestriesKey}, repository::RepositoryId, to_bytes}, vcerror::VCError, workspace::op::refreshpending::refresh_pending};

use super::{get_branch, get_latest_commit};

#[derive(Debug, Deserialize, Serialize, Clone, TryFromMultipart)]
pub struct MergeArgs {
    pub repository_id: RepositoryId,
    pub branch_name: String,
}

pub fn merge(db: &Database, blob_path: &PathBuf, branch_name: &String) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let Some(from_branch) = get_branch(&r, branch_name)? else {
        return Err(VCError::FindError(format!("Branch named {} does not exist", branch_name)));
    };

    let Some(latest_commit) = get_latest_commit(&r, &from_branch)? else {
        return Err(VCError::FindError(format!("Cannot get latest commit on branch {}", branch_name)));
    };
    
    // write files from merge
    for ancestry in r.scan().secondary::<Ancestries>(AncestriesKey::root_full_id)?.start_with(latest_commit.root_win_file_id) {
        let ancestry = ancestry.unwrap();
        let committed_file = r.get().primary::<CommittedFile>(ancestry.file_id)?.unwrap();
        let full_path = env::current_dir()?.join(ancestry.path);
        match committed_file.entry {
            FileEntry::File(bytes) => {
                let bytes = to_bytes(&bytes, blob_path)?;
                if let Some(parent) = full_path.parent() {
                    fs::create_dir_all(parent)?;
                }                
                fs::write(full_path, bytes)?;
            },
            FileEntry::Directory => {
                fs::create_dir_all(full_path)?; 
            },
        }
    }
    
    //TODO: implement merge resolving
    refresh_pending(&db)?;

    Ok(())
}