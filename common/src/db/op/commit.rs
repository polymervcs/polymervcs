use std::path::PathBuf;

use axum_typed_multipart::TryFromMultipart;
use bytes::Bytes;
use chrono::Utc;
use native_db::Database;

use crate::{db::{branch::BranchId, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestries::Ancestries, onetomany::branchcommits::{BranchCommits, BranchCommitsId}, repository::{Repository, RepositoryId}}, pvcserror::PVCSError};

#[derive(Debug, TryFromMultipart)]
pub struct CommitArgs {
    pub message: String,
    pub branch_id: BranchId,
    pub base_commit_id: Option<CommitId>,
    pub root_file_id: FileId,

    pub new_blobs: Vec<Bytes>,
    pub new_ancestries: Vec<Ancestries>,
}

pub fn commit(db: &Database, blob_path: &PathBuf, args: CommitArgs) -> Result<(), PVCSError> {
    let r = db.r_transaction()?;

    let blob_size = r.get().primary::<Repository>(RepositoryId::default())?.unwrap().blob_size;

    let root_file = CommittedFile {
        file_id: args.root_file_id,
        entry: FileEntry::Directory,
    };
    
    let creation_time = Utc::now();
    let commit_id = CommitId::new(creation_time);

    let rw = db.rw_transaction()?;{
        rw.insert(Commit {
            commit_id,
            creation_time,
            message: args.message.clone(),
            root_file_id: args.root_file_id,
        })?;
        rw.insert(BranchCommits {
            branch_commits_id: BranchCommitsId::new(creation_time),
            branch_id: args.branch_id.clone(),
            commit_id,
        })?;
        for ancestry in args.new_ancestries {
            rw.insert(ancestry)?;
        }
    }   
    rw.commit()?;

    Ok(())
}
