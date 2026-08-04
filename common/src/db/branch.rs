use std::future::Future;
use std::pin::Pin;

use ignorable::PartialEq;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::user::{User, UserId}, pvcserror::PVCSError};
use crate::db::datetime::DateTime;

use super::{commit::{Commit, CommitId}, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}};

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Default, Clone, Copy, toasty::Embed)]
pub struct BranchId(pub Uuid);

impl BranchId {
    pub fn default() -> Self {
        BranchId(Uuid::from_u128(0))
    }

    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.as_second() as u64, time.0.subsec_nanosecond() as u32);
        BranchId(Uuid::new_v7(timestamp))
    }

    pub async fn get_parent_commit(&self, db: &mut dyn toasty::Executor) -> Result<Option<Commit>, PVCSError> {
        let Some(branch_parent) = BranchParents::get(db, self).await? else {
            return Ok(None);
        };

        Ok(match branch_parent.parent.0 {
            Parent::Branch(_) => None,
            Parent::Commit(commit_id) => Commit::get(db, &commit_id).await?
        })
    }

    pub fn get_full_branch_name<'a>(&'a self, db: &'a mut dyn toasty::Executor) -> Pin<Box<dyn Future<Output = Result<String, PVCSError>> + Send + 'a>> {
        Box::pin(async move {
            let Some(branch) = Branch::filter_by_branch_id(self).first().exec(db).await? else {
                return Err(PVCSError::FindError("Branch doesn't exist".to_owned()));
            };

            let Some(branch_parent) = branch.branch_parent().exec(db).await? else {
                return Ok(branch.name.to_owned())
            };

            let parent_name = match branch_parent.parent.0 {
                Parent::Branch(branch_id) => branch_id.get_full_branch_name(db).await?,
                Parent::Commit(commit_id) => {
                    let Some(branch) = Branch::get_from_commit_id(db, &commit_id).await? else {
                        return Err(PVCSError::FindError("Commit doesn't exist".to_owned()));
                    };
                    branch.branch_id.get_full_branch_name(db).await?
                },
            };

            Ok(format!("{}/{}", parent_name, branch.name))
        })
    }

    pub async fn get_latest_commit(&self, db: &mut dyn toasty::Executor) -> Result<Option<Commit>, PVCSError> {
        let branch_commits = BranchCommits::filter_by_branch_id(self).exec(db).await?;

        let mut commits = vec![];
        for branch_commit in branch_commits {
            if let Ok(commit) = branch_commit.commit().exec(db).await {
                commits.push(commit);
            }
        }

        Ok(commits.into_iter().max_by_key(|c| c.creation_time.clone()))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct Branch {
    #[key]
    pub branch_id: BranchId,
    #[unique]
    pub name: String,
    #[index]
    pub creation_time: DateTime,
    #[index]
    pub user_id: UserId,
    #[has_many]
    #[ignored(PartialEq)]
    #[serde(skip_serializing)]
    pub branch_commits: toasty::Deferred<Vec<BranchCommits>>,
    #[has_one]
    #[ignored(PartialEq)]
    #[serde(skip_serializing)]
    pub branch_parent: toasty::Deferred<Option<BranchParents>>,
    #[belongs_to(references = user_id)]
    #[ignored(PartialEq)]
    #[serde(skip_serializing)]
    pub user: toasty::Deferred<Option<User>>,
}

impl Branch {
    pub async fn get(db: &mut dyn toasty::Executor, branch_id: &BranchId) -> Result<Option<Branch>, PVCSError> {
        Ok(Branch::filter_by_branch_id(branch_id).first().exec(db).await?)
    }

    pub async fn get_all(db: &mut dyn toasty::Executor) -> Result<Vec<Branch>, PVCSError> {
        Ok(Branch::all().exec(db).await?)
    }

    pub async fn get_from_full_branch_name(db: &mut dyn toasty::Executor, full_branch_name: &str) -> Result<Option<Branch>, PVCSError> {
        let (_, branch_name) = full_branch_name.rsplit_once("/").unwrap_or(("", full_branch_name));
        let Some(branch) = Branch::filter_by_name(branch_name).first().exec(db).await? else {
            return Ok(None);
        };

        if full_branch_name == branch.branch_id.get_full_branch_name(db).await? {
            Ok(Some(branch))
        } else {
            Ok(None)
        }
    }

    pub async fn get_from_commit_id(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Option<Branch>, PVCSError> {
        let Some(branch_commit) = BranchCommits::get_from_commit_id(db, commit_id).await? else {
            return Err(PVCSError::FindError(format!("BranchCommits with \"commit_id\" {} does not exist", commit_id.0.to_string())));
        };

        Ok(Some(branch_commit.branch().exec(db).await?))
    }

    pub async fn get_parent(db: &mut dyn toasty::Executor, branch: &Branch) -> Result<Option<Branch>, PVCSError> {
        let Some(branch_parent) = branch.branch_parent().exec(db).await? else {
            return Ok(None);
        };

        Ok(match branch_parent.parent.0 {
            Parent::Branch(branch_id) => Branch::get(db, &branch_id).await?,
            Parent::Commit(commit_id) => Branch::get_from_commit_id(db, &commit_id).await?,
        })
    }

    pub async fn get_child(db: &mut dyn toasty::Executor, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, PVCSError> {
        for branch_parent in BranchParents::all().exec(db).await? {
            if branch_parent.parent.0 != Parent::Branch(parent_branch.branch_id) { continue; }

            let Ok(child_branch) = branch_parent.branch().exec(db).await else { continue; };
            if child_branch.name == child_branch_name {
                return Ok(Some(child_branch));
            }
        }

        Ok(None)
    }

    pub async fn get_latest_working_parent(db: &mut dyn toasty::Executor, branch_id: &BranchId) -> Result<Parent, PVCSError> {
        let branch_commits = BranchCommits::filter_by_branch_id(branch_id).exec(db).await?;

        let mut commits: Vec<Commit> = vec![];
        for branch_commit in branch_commits {
            if let Ok(commit) = branch_commit.commit().exec(db).await {
                commits.push(commit);
            }
        }

        // Get latest commit on branch
        commits.sort_by(|a, b| a.creation_time.0.cmp(&b.creation_time.0));

        let parent = if let Some(commit) = commits.get(0) {
            Parent::Commit(commit.commit_id)
        } else {
            Parent::Branch(branch_id.clone())
        };

        Ok(parent)
    }
}
