use std::future::Future;
use std::pin::Pin;

use ignorable::PartialEq;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::user::UserId};

use super::{commit::{Commit, CommitId}, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}};

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Default, Clone, Copy, toasty::Embed)]
pub struct BranchId(pub Uuid);

impl std::fmt::Display for BranchId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.to_string())
    }
}

impl BranchId {
    pub fn default() -> Self {
        BranchId(Uuid::from_u128(0))
    }

    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        BranchId(Uuid::new_v7(timestamp))
    }

    pub async fn get_parent_commit(&self, db: &mut dyn toasty::Executor) -> Result<Option<Commit>, anyhow::Error> {
        let Some(branch_parent) = BranchParents::filter_by_branch_id(self).first().exec(db).await? else {
            return Ok(None);
        };

        Ok(match branch_parent.parent.0 {
            Parent::Branch(_) => None,
            Parent::Commit(commit_id) => Commit::filter_by_commit_id(&commit_id).first().exec(db).await?
        })
    }

    pub fn get_full_branch_name<'a>(&'a self, db: &'a mut dyn toasty::Executor) -> Pin<Box<dyn Future<Output = Result<String, anyhow::Error>> + Send + 'a>> {
        Box::pin(async move {
            let Some(branch) = Branch::filter_by_branch_id(self).first().exec(db).await? else {
                return Err(anyhow::anyhow!("Branch doesn't exist"));
            };

            let Some(branch_parent) = branch.branch_parent().exec(db).await? else {
                return Ok(branch.name.to_owned())
            };

            let parent_name = match branch_parent.parent.0 {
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

        Ok(commits.into_iter().max_by_key(|c| c.creation_time.clone()))
    }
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
    #[has_many]
    #[ignored(PartialEq)]
    #[serde(skip_serializing, default)]
    pub branch_commits: toasty::Deferred<Vec<BranchCommits>>,
    #[has_one]
    #[ignored(PartialEq)]
    #[serde(skip_serializing, default)]
    pub branch_parent: toasty::Deferred<Option<BranchParents>>,
}

impl Branch {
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
            return Err(anyhow::anyhow!("BranchCommits with \"commit_id\" {} does not exist", commit_id.0.to_string()));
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

        Branch::get_from_parent(db, &branch_parent.parent.0).await
    }

    pub async fn get_child(db: &mut dyn toasty::Executor, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, anyhow::Error> {
        for branch_parent in BranchParents::all().exec(db).await? {
            let Some(candidate_parent) = Branch::get_from_parent(db, &branch_parent.parent.0).await? else { continue; };
            if candidate_parent.branch_id != parent_branch.branch_id { continue; }

            let Ok(child_branch) = branch_parent.branch().exec(db).await else { continue; };
            if child_branch.name == child_branch_name {
                return Ok(Some(child_branch));
            }
        }

        Ok(None)
    }

    pub async fn get_latest_working_parent(db: &mut dyn toasty::Executor, branch_id: &BranchId) -> Result<Parent, anyhow::Error> {
        let branch_commits = BranchCommits::filter_by_branch_id(branch_id).exec(db).await?;

        let mut commits: Vec<Commit> = vec![];
        for branch_commit in branch_commits {
            if let Ok(commit) = branch_commit.commit().exec(db).await {
                commits.push(commit);
            }
        }

        // Get latest commit on branch
        commits.sort_by(|a, b| a.creation_time.cmp(&b.creation_time));

        let parent = if let Some(commit) = commits.get(0) {
            Parent::Commit(commit.commit_id)
        } else {
            Parent::Branch(branch_id.clone())
        };

        Ok(parent)
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct EditedBranch {
    #[key]
    pub branch_id: BranchId,
    #[index]
    pub time: jiff::Timestamp,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct DeletedBranch {
    #[key]
    pub branch_id: BranchId,
    #[index]
    pub time: jiff::Timestamp,
}