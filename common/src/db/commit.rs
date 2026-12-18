use serde::{Deserialize, Serialize};

use super::{branch::Branch, file::FileId, lock::Lock, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, user::UserId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy, PartialOrd, Eq, Ord, Hash, toasty::Embed)]
pub struct CommitId(pub u64);

impl std::fmt::Display for CommitId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl CommitId {
    #[must_use]
    pub fn new(repo_commit_count: u64) -> Self {
        CommitId(repo_commit_count)
    }

    pub async fn get_branch(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Option<Branch>, anyhow::Error> {
        let Some(branch_commit) = BranchCommits::filter_by_commit_id(commit_id).first().exec(db).await? else {
            return Ok(None);
        };

        Ok(Some(branch_commit.branch().exec(db).await?))
    }

    // Why the commit can't be deleted (Err), or Ok(()) if it can. Only a branch's latest commit can go, and only
    // while no branch or merge builds on it, so deleting it never changes another commit's history.
    // FindCommitsAndDisplayData::deletable_commit_ids works out the same from already loaded data.
    #[must_use = "a blocker means the delete must be refused"]
    pub async fn get_delete_blocker(&self, db: &mut dyn toasty::Executor) -> Result<Result<(), CommitDeleteBlocker>, anyhow::Error> {
        let Some(branch) = CommitId::get_branch(db, self).await? else {
            return Err(anyhow::anyhow!("Commit {:?} has no branch", self));
        };

        if branch.branch_id.get_latest_commit(db).await?.map(|commit| commit.commit_id) != Some(*self) {
            return Ok(Err(CommitDeleteBlocker::NotLatest));
        }

        let has_child_branches = BranchParents::filter(BranchParents::fields().parent().commit().matches(|parent| parent.inner().eq(self)))
            .first()
            .exec(db).await?
            .is_some();
        if has_child_branches {
            return Ok(Err(CommitDeleteBlocker::HasChildBranches));
        }

        if Commit::filter(Commit::fields().merge_from_commit_id().eq(Some(*self))).first().exec(db).await?.is_some() {
            return Ok(Err(CommitDeleteBlocker::MergedFrom));
        }

        if Lock::filter(Lock::fields().holder_commit_id().eq(Some(*self))).first().exec(db).await?.is_some() {
            return Ok(Err(CommitDeleteBlocker::RetainsLocks));
        }

        Ok(Ok(()))
    }
}

// Why a commit can't be deleted, checked in this order. Its message is what the user is shown.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, thiserror::Error)]
pub enum CommitDeleteBlocker {
    #[error("Only the latest commit on a branch can be deleted")]
    NotLatest,
    #[error("This commit has branches created from it and cannot be deleted")]
    HasChildBranches,
    #[error("This commit has been merged from and cannot be deleted")]
    MergedFrom,
    #[error("File locks are retained by this commit, so they must be removed before it can be deleted")]
    RetainsLocks,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct Commit {
    #[key]
    pub commit_id: CommitId,
    #[index]
    pub root_file_id: FileId,
    pub message: String,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[index]
    pub user_id: UserId,
    #[index]
    pub parent_commit_id: Option<CommitId>,
    #[index]
    pub merge_from_commit_id: Option<CommitId>,
    #[index]
    pub revision: u64,
    #[has_one]
    #[serde(skip_serializing, default)]
    pub branch_commit: toasty::Deferred<Option<BranchCommits>>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct DeletedCommit {
    #[key]
    pub commit_id: CommitId,
    #[index]
    pub time: jiff::Timestamp,
    #[index]
    pub revision: u64,
}
