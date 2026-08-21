use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, commit::Commit, committedfile::CommittedFile, lock::Lock, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, path::FilePath, repository::{Repository, RepositoryId}}, pvcserror::PVCSError};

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

pub async fn sync(db: &mut dyn toasty::Executor, since: jiff::Timestamp) -> Result<SyncResponse, PVCSError> {
    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(db).await? else {
        return Err(PVCSError::RepositoryError("Could not read Repository table".to_owned()));
    };

    let (branches , commits, branch_commits, branch_parents, committed_files, file_paths, ancestries ) = toasty::batch((
        Branch::filter(Branch::fields().creation_time().gt(&since)),
        Commit::filter(Commit::fields().creation_time().gt(&since)),
        BranchCommits::filter(BranchCommits::fields().creation_time().gt(&since)),
        BranchParents::filter(BranchParents::fields().creation_time().gt(&since)),
        CommittedFile::filter(CommittedFile::fields().creation_time().gt(&since)),
        FilePath::filter(FilePath::fields().creation_time().gt(&since)),
        Ancestry::filter(Ancestry::fields().creation_time().gt(&since)),
    )).exec(db).await?;

    // Locks have no delete/release path in the codebase yet, so there's no way
    // for a client to learn about a released lock via a delta; just send the
    // full (small) table every time instead of solving that speculatively.
    let locks = Lock::all().exec(db).await?;

    Ok(SyncResponse { repository, branches, commits, branch_commits, branch_parents, committed_files, file_paths, ancestries, locks })
}
