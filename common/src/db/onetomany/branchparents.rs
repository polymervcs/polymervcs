use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, onetomany::branchcommits::BranchCommits};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, toasty::Embed)]
pub enum Parent {
    // Both tuple fields would otherwise map to the same `{field}_inner` column.
    #[column(variant = "branch")]
    Branch(#[column("branch_id")] BranchId),
    #[column(variant = "commit")]
    Commit(#[column("commit_id")] CommitId),
}

// Why a commit can't be made from a parent. Its message is what the user is shown.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, thiserror::Error)]
pub enum CommitBlocker {
    // Another commit on the parent's branch already follows it, so the branch would fork.
    #[error("A commit on this branch already has this parent. Commit from the branch's latest commit or create a new branch")]
    ParentAlreadyFollowed,
}

impl Default for Parent {
    fn default() -> Self {
        Parent::Branch(BranchId::default())
    }
}

impl Parent {
    pub async fn get_commit_id(&self, db: &mut dyn toasty::Executor) -> Result<Option<CommitId>, anyhow::Error> {
        Ok(match self {
            Parent::Branch(branch_id) => branch_id.get_parent_commit(db).await?.map(|commit| commit.commit_id),
            Parent::Commit(commit_id) => Some(*commit_id),
        })
    }

    #[must_use = "a blocker means the commit must be refused"]
    pub async fn get_commit_blocker(&self, db: &mut dyn toasty::Executor) -> Result<Result<(), CommitBlocker>, anyhow::Error> {
        let Some(branch) = Branch::get_from_parent(db, self).await? else {
            return Err(anyhow::anyhow!("Parent {:?} has no branch", self));
        };

        let parent_commit_id = self.get_commit_id(db).await?;
        let has_same_parent = match parent_commit_id {
            Some(_) => Commit::fields().parent_commit_id().eq(parent_commit_id),
            None => Commit::fields().parent_commit_id().is_none(),
        };

        for commit in Commit::filter(has_same_parent).exec(db).await? {
            if BranchCommits::filter_by_branch_id_and_commit_id(branch.branch_id, commit.commit_id).first().exec(db).await?.is_some() {
                return Ok(Err(CommitBlocker::ParentAlreadyFollowed));
            }
        }

        Ok(Ok(()))
    }

    // What a workspace working from this falls back to once the deleted commits and branches are gone: a
    // deleted commit goes back to the latest surviving commit before it on its branch, or else the branch,
    // and a deleted branch to what it was created from. The deleted rows have to still be there, since they
    // say where each one was.
    pub async fn get_surviving(&self, db: &mut dyn toasty::Executor, deleted_commits: &HashSet<CommitId>, deleted_branches: &HashSet<BranchId>) -> Result<Parent, anyhow::Error> {
        let mut parent = self.clone();
        loop {
            parent = match parent {
                Parent::Commit(commit_id) => {
                    if !deleted_commits.contains(&commit_id) { return Ok(Parent::Commit(commit_id)); }

                    let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
                        return Err(anyhow::anyhow!("Commit {:?} does not exist", commit_id));
                    };
                    let Some(branch) = CommitId::get_branch(db, &commit_id).await? else {
                        return Err(anyhow::anyhow!("Commit {:?} has no branch", commit_id));
                    };

                    // Not the branch's latest, since the workspace's files build on what came before the deleted commit.
                    // A parent on another branch is what the branch was created from, which the branch falls back to.
                    let parent_on_branch = match &commit.parent_commit_id {
                        Some(parent_commit_id) => BranchCommits::filter_by_branch_id_and_commit_id(branch.branch_id, parent_commit_id).first().exec(db).await?,
                        None => None,
                    };

                    match parent_on_branch {
                        Some(branch_commit) => Parent::Commit(branch_commit.commit_id),
                        None => Parent::Branch(branch.branch_id),
                    }
                },
                Parent::Branch(branch_id) => {
                    if !deleted_branches.contains(&branch_id) { return Ok(Parent::Branch(branch_id)); }

                    let Some(branch_parent) = BranchParents::filter_by_branch_id(branch_id).first().exec(db).await? else {
                        return Err(anyhow::anyhow!("Branch {} was deleted and has no parent to fall back to", branch_id));
                    };
                    branch_parent.parent
                },
            };
        }
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct BranchParents {
    #[key]
    pub branch_id: BranchId,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[index]
    pub revision: u64,
    pub parent: Parent,
    #[belongs_to(references = branch_id)]
    #[serde(skip_serializing, default)]
    pub branch: toasty::Deferred<Branch>,
}
