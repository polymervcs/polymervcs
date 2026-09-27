use std::future::Future;
use std::pin::Pin;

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

        Ok(match branch_parent.parent {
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
    #[serde(skip_serializing, default)]
    pub branch_commits: toasty::Deferred<Vec<BranchCommits>>,
    #[has_one]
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

        Branch::get_from_parent(db, &branch_parent.parent).await
    }

    pub async fn get_child(db: &mut dyn toasty::Executor, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, anyhow::Error> {
        // A child branches off either the parent branch itself (before it had commits) or one of its commits.
        let parent_commit_ids: Vec<u64> = BranchCommits::filter_by_branch_id(&parent_branch.branch_id).exec(db).await?
            .into_iter()
            .map(|branch_commit| branch_commit.commit_id.0)
            .collect();

        // Newtype paths only support `in_list` on their wrapped column, hence `.inner()` to reach it.
        let child_branch_ids: Vec<Uuid> = BranchParents::filter(
            BranchParents::fields().parent().branch().matches(|branch| branch.inner().eq(&parent_branch.branch_id))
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

#[cfg(all(test, feature = "non-wasm"))]
mod tests {
    use toasty_driver_turso::Turso;

    use crate::{db::file::FileId, db_models};

    use super::*;

    async fn create_branch(db: &mut toasty::Db, name: &str, parent: Option<Parent>) -> Branch {
        let creation_time = jiff::Timestamp::now();
        let branch_id = BranchId::new(&creation_time);
        let branch = toasty::create!(Branch { branch_id, name, creation_time, user_id: UserId::default() }).exec(db).await.unwrap();
        if let Some(parent) = parent {
            toasty::create!(BranchParents { branch_id, creation_time, parent }).exec(db).await.unwrap();
        }
        branch
    }

    async fn create_commit(db: &mut toasty::Db, branch: &Branch, commit_id: CommitId) {
        let creation_time = jiff::Timestamp::now();
        toasty::create!(Commit { commit_id, creation_time, message: "", root_file_id: FileId::default(), user_id: UserId::default() }).exec(db).await.unwrap();
        toasty::create!(BranchCommits { branch_id: branch.branch_id, commit_id, creation_time }).exec(db).await.unwrap();
    }

    async fn child_id(db: &mut toasty::Db, parent: &Branch, name: &str) -> Option<BranchId> {
        Branch::get_child(db, parent, name).await.unwrap().map(|branch| branch.branch_id)
    }

    #[tokio::test]
    async fn get_child_matches_both_parent_variants() {
        let mut db = toasty::Db::builder().models(db_models()).build(Turso::in_memory()).await.unwrap();
        db.push_schema().await.unwrap();

        let main = create_branch(&mut db, "main", None).await;
        create_commit(&mut db, &main, CommitId(1)).await;
        let from_branch = create_branch(&mut db, "from-branch", Some(Parent::Branch(main.branch_id))).await;
        let from_commit = create_branch(&mut db, "from-commit", Some(Parent::Commit(CommitId(1)))).await;
        // Same name as main's child, but under a different parent.
        let nested = create_branch(&mut db, "from-commit", Some(Parent::Branch(from_branch.branch_id))).await;
        let other = create_branch(&mut db, "other", None).await;
        create_commit(&mut db, &other, CommitId(2)).await;
        let unrelated = create_branch(&mut db, "unrelated", Some(Parent::Commit(CommitId(2)))).await;

        assert_eq!(child_id(&mut db, &main, "from-branch").await, Some(from_branch.branch_id));
        assert_eq!(child_id(&mut db, &main, "from-commit").await, Some(from_commit.branch_id));
        assert_eq!(child_id(&mut db, &from_branch, "from-commit").await, Some(nested.branch_id));
        assert_eq!(child_id(&mut db, &main, "unrelated").await, None);
        assert_eq!(child_id(&mut db, &other, "unrelated").await, Some(unrelated.branch_id));
        // No commits and no children.
        assert_eq!(child_id(&mut db, &nested, "from-commit").await, None);
    }
}
