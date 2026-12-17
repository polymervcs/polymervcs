use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{db::user::UserId};

use super::{commit::{Commit, CommitId}, lock::Lock, manytomany::lockruledestinations::LockRuleDestinations, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}};

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Default, Clone, Copy, toasty::Embed)]
pub struct BranchId(pub Uuid);

impl std::fmt::Display for BranchId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.to_string())
    }
}

impl BranchId {
    pub fn new(time: &jiff::Timestamp) -> Self {
        BranchId(crate::db::uuid_v7(time))
    }

    pub async fn get_parent_commit(&self, db: &mut dyn toasty::Executor) -> Result<Option<Commit>, anyhow::Error> {
        let mut branch_id = *self;
        loop {
            let Some(branch_parent) = BranchParents::filter_by_branch_id(branch_id).first().exec(db).await? else {
                return Ok(None);
            };

            match branch_parent.parent {
                Parent::Branch(parent_branch_id) => branch_id = parent_branch_id,
                Parent::Commit(commit_id) => return Ok(Commit::filter_by_commit_id(commit_id).first().exec(db).await?),
            }
        }
    }

    pub fn get_full_branch_name<'a>(&'a self, db: &'a mut dyn toasty::Executor) -> Pin<Box<dyn Future<Output = Result<String, anyhow::Error>> + Send + 'a>> {
        Box::pin(async move {
            let Some(branch) = Branch::filter_by_branch_id(self).first().exec(db).await? else {
                return Err(anyhow::anyhow!("Branch doesn't exist"));
            };

            let Some(branch_parent) = branch.branch_parent().exec(db).await? else {
                return Ok(branch.name.to_owned())
            };

            let parent_name = match branch_parent.parent {
                Parent::Branch(branch_id) => branch_id.get_full_branch_name(db).await?,
                Parent::Commit(commit_id) => {
                    let Some(branch) = Branch::get_from_commit_id(db, &commit_id).await? else {
                        return Err(anyhow::anyhow!("Commit doesn't exist"));
                    };
                    branch.branch_id.get_full_branch_name(db).await?
                },
            };

            Ok(format!("{}/{}", parent_name, branch.name))
        })
    }

    pub async fn get_latest_commit(&self, db: &mut dyn toasty::Executor) -> Result<Option<Commit>, anyhow::Error> {
        let branch_commits = BranchCommits::filter_by_branch_id(self).exec(db).await?;

        let mut commits = vec![];
        for branch_commit in branch_commits {
            if let Ok(commit) = branch_commit.commit().exec(db).await {
                commits.push(commit);
            }
        }

        // Commits on a branch can't share a parent, so only its latest isn't the parent of another
        let parent_commit_ids = commits.iter().filter_map(|c| c.parent_commit_id).collect::<HashSet<_>>();
        Ok(commits.into_iter().find(|c| !parent_commit_ids.contains(&c.commit_id)))
    }

    pub async fn get_delete_blocker(&self, db: &mut dyn toasty::Executor) -> Result<Option<BranchDeleteBlocker>, anyhow::Error> {
        if BranchParents::filter_by_branch_id(self).first().exec(db).await?.is_none() {
            return Ok(Some(BranchDeleteBlocker::Root));
        }

        if BranchCommits::filter_by_branch_id(self).first().exec(db).await?.is_some() {
            return Ok(Some(BranchDeleteBlocker::HasCommits));
        }

        let has_child_branches = BranchParents::filter(BranchParents::fields().parent().branch().matches(|parent| parent.inner().eq(self)))
            .first()
            .exec(db).await?
            .is_some();
        if has_child_branches {
            return Ok(Some(BranchDeleteBlocker::HasChildBranches));
        }

        if LockRuleDestinations::filter_by_branch_id(self).first().exec(db).await?.is_some() {
            return Ok(Some(BranchDeleteBlocker::InLockRules));
        }

        let has_locks = Lock::filter(Lock::fields().holder_branch_id().eq(self).or(Lock::fields().destination_branch_id().eq(self)))
            .first()
            .exec(db).await?
            .is_some();
        if has_locks {
            return Ok(Some(BranchDeleteBlocker::HasLocks));
        }

        Ok(None)
    }
}

// Why a branch can't be deleted, checked in this order. Its message is what the user is shown.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, thiserror::Error)]
pub enum BranchDeleteBlocker {
    #[error("The root branch can't be deleted")]
    Root,
    #[error("This branch has commits and cannot be deleted")]
    HasCommits,
    #[error("This branch has child branches and cannot be deleted")]
    HasChildBranches,
    #[error("Lock rules apply to this branch, so it must be removed from them before it can be deleted")]
    InLockRules,
    #[error("Files are locked on or toward this branch, so their locks must be removed before it can be deleted")]
    HasLocks,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct Branch {
    #[key]
    pub branch_id: BranchId,
    #[index]
    pub name: String,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[index]
    pub user_id: UserId,
    #[index]
    pub revision: u64,
    #[has_many]
    #[serde(skip_serializing, default)]
    pub branch_commits: toasty::Deferred<Vec<BranchCommits>>,
    #[has_one]
    #[serde(skip_serializing, default)]
    pub branch_parent: toasty::Deferred<Option<BranchParents>>,
}

impl Branch {
    pub fn validate_name(name: &str) -> Result<(), &'static str> {
        if name.is_empty() {
            return Err("Enter a branch name");
        }
        if name.contains('/') {
            return Err("Branch names can't contain /, which separates the names in a full name like main/feature");
        }
        Ok(())
    }

    pub async fn get_from_full_branch_name(db: &mut dyn toasty::Executor, full_branch_name: &str) -> Result<Option<Branch>, anyhow::Error> {
        let (_, branch_name) = full_branch_name.rsplit_once("/").unwrap_or(("", full_branch_name));

        for branch in Branch::filter(Branch::fields().name().eq(branch_name)).exec(db).await? {
            if full_branch_name == branch.branch_id.get_full_branch_name(db).await? {
                return Ok(Some(branch));
            }
        }

        Ok(None)
    }

    pub async fn get_from_commit_id(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Option<Branch>, anyhow::Error> {
        let Some(branch_commit) = BranchCommits::filter_by_commit_id(commit_id).first().exec(db).await? else {
            return Ok(None);
        };

        Ok(Some(branch_commit.branch().exec(db).await?))
    }

    pub async fn get_from_parent(db: &mut dyn toasty::Executor, parent: &Parent) -> Result<Option<Branch>, anyhow::Error> {
        Ok(match parent {
            Parent::Branch(branch_id) => Branch::filter_by_branch_id(branch_id).first().exec(db).await?,
            Parent::Commit(commit_id) => Branch::get_from_commit_id(db, commit_id).await?,
        })
    }

    pub async fn get_parent(db: &mut dyn toasty::Executor, branch: &Branch) -> Result<Option<Branch>, anyhow::Error> {
        let Some(branch_parent) = branch.branch_parent().exec(db).await? else {
            return Ok(None);
        };

        Branch::get_from_parent(db, &branch_parent.parent).await
    }

    pub async fn get_child(db: &mut dyn toasty::Executor, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, anyhow::Error> {
        // A child branches off either the parent branch itself (before it had commits) or one of its commits.
        let parent_commit_ids: Vec<u64> = BranchCommits::filter_by_branch_id(parent_branch.branch_id).exec(db).await?
            .into_iter()
            .map(|branch_commit| branch_commit.commit_id.0)
            .collect();

        // Newtype paths only support `in_list` on their wrapped column, hence `.inner()` to reach it.
        let child_branch_ids: Vec<Uuid> = BranchParents::filter(
            BranchParents::fields().parent().branch().matches(|branch| branch.inner().eq(parent_branch.branch_id))
                .or(BranchParents::fields().parent().commit().matches(|commit| commit.inner().inner().in_list(parent_commit_ids)))
        ).exec(db).await?
            .into_iter()
            .map(|branch_parent| branch_parent.branch_id.0)
            .collect();

        Ok(Branch::filter(
            Branch::fields().name().eq(child_branch_name)
                .and(Branch::fields().branch_id().inner().in_list(child_branch_ids))
        ).first().exec(db).await?)
    }

    pub async fn get_latest_working_parent(db: &mut dyn toasty::Executor, branch_id: &BranchId) -> Result<Parent, anyhow::Error> {
        Ok(match branch_id.get_latest_commit(db).await? {
            Some(commit) => Parent::Commit(commit.commit_id),
            None => Parent::Branch(*branch_id),
        })
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct DeletedBranch {
    #[key]
    pub branch_id: BranchId,
    #[index]
    pub time: jiff::Timestamp,
    #[index]
    pub revision: u64,
}
