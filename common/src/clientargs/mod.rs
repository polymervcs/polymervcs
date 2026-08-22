use serde::{Serialize, Deserialize};

use crate::db::{branch::Branch, commit::Commit, committedfile::CommittedFile, filepath::FilePath, lock::Lock, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, repository::Repository};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SyncResponse {
    pub repository: Repository,
    pub branches: Vec<Branch>,
    pub commits: Vec<Commit>,
    pub branch_commits: Vec<BranchCommits>,
    pub branch_parents: Vec<BranchParents>,
    pub committed_files: Vec<CommittedFile>,
    pub file_paths: Vec<FilePath>,
    pub ancestries: Vec<Ancestry>,
    pub locks: Vec<Lock>,
}