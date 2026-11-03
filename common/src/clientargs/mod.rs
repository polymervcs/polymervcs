use std::collections::HashSet;

use serde::{Serialize, Deserialize};

use crate::db::{blob::Blob, branch::{Branch, BranchId}, commit::{Commit, CommitId}, commitchange::CommitChange, committedfile::CommittedFile, diff::Rename, file::FileId, filepath::FilePath, lock::Lock, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}, repository::Repository};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SyncResponse {
    pub repository: Repository,
    pub full_resync: bool,
    pub branches: Vec<Branch>,
    pub commits: Vec<Commit>,
    pub branch_commits: Vec<BranchCommits>,
    pub branch_parents: Vec<BranchParents>,
    pub committed_files: Vec<CommittedFile>,
    pub file_paths: Vec<FilePath>,
    pub ancestries: Vec<Ancestry>,
    pub commit_changes: Vec<CommitChange>,
    pub locks: Vec<Lock>,
    pub deleted_branches: Vec<BranchId>,
    pub deleted_commits: Vec<CommitId>,
}

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct CommitArgs {
    pub message: String,
    pub parent: Parent,
    pub merge: Option<CommitId>,
    pub root_file_id: FileId,
    pub renames: Vec<Rename>,
    pub new_blobs: HashSet<Blob>,
    pub new_ancestries: Vec<Ancestry>,
    pub new_files: Vec<CommittedFile>,
    pub new_paths: Vec<FilePath>,
}

/// The metadata for a commit, sent as the first frame of a [`CommitFrame`] stream.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CommitMeta {
    pub message: String,
    pub parent: Parent,
    pub merge: Option<CommitId>,
    pub root_file_id: FileId,
    pub renames: Vec<Rename>,
}

/// A single frame of a commit, streamed from the client to the server in place of a
/// multipart form. The client sends one [`CommitFrame::Meta`] followed by any number of
/// blob/ancestry/path/file frames. Their rows' `revision` and `creation_time` are ignored, since the
/// server stamps its own.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum CommitFrame {
    Meta(CommitMeta),
    Blob(Blob),
    Ancestry(Ancestry),
    Path(FilePath),
    File(CommittedFile),
}