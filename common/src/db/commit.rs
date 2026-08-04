use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use super::{branch::{Branch, BranchId}, file::FileId, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}, user::{User, UserId}};
use crate::{db::datetime::DateTime, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy, PartialOrd, Eq, Ord, Hash, toasty::Embed)]
pub struct CommitId(pub u64);

impl CommitId {
    pub fn new(repo_commit_count: u64) -> Self {
        CommitId(repo_commit_count)
    }

    pub async fn get_branch(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Option<Branch>, PVCSError> {
        let Some(branch_commit) = BranchCommits::get_from_commit_id(db, commit_id).await? else {
            return Err(PVCSError::FindError(format!("BranchCommits with \"commit_id\" {} does not exist", commit_id.0.to_string())));
        };

        Ok(Some(branch_commit.branch().exec(db).await?))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct Commit {
    #[key]
    pub commit_id: CommitId,
    #[index]
    pub root_file_id: FileId,
    pub message: String,
    #[index]
    pub creation_time: DateTime,
    #[index]
    pub user_id: UserId,
    #[has_one]
    #[ignored(PartialEq)]
    #[serde(skip_serializing)]
    pub branch_commit: toasty::Deferred<Option<BranchCommits>>,
    #[belongs_to(references = user_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing)]
    pub user: toasty::Deferred<Option<User>>,
}

impl Commit {
    pub async fn get(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Option<Commit>, PVCSError> {
        Ok(Commit::filter_by_commit_id(commit_id).first().exec(db).await?)
    }

    pub async fn get_parent_from_branch_id(db: &mut dyn toasty::Executor, branch_id: &BranchId) -> Result<Option<Commit>, PVCSError> {
        let Some(parent) = BranchParents::get(db, branch_id).await? else {
            return Ok(None);
        };

        Ok(match parent.parent.0 {
            Parent::Branch(_) => None,
            Parent::Commit(commit_id) => Commit::get(db, &commit_id).await?
        })
    }
}
