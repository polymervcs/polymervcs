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

impl Default for Parent {
    fn default() -> Self {
        Parent::Branch(BranchId::default())
    }
}

impl Parent {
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

                    let Some(commit) = Commit::filter_by_commit_id(&commit_id).first().exec(db).await? else {
                        return Err(anyhow::anyhow!("Commit {:?} does not exist", commit_id));
                    };
                    let Some(branch) = CommitId::get_branch(db, &commit_id).await? else {
                        return Err(anyhow::anyhow!("Commit {:?} has no branch", commit_id));
                    };

                    // Not the branch's latest, since the workspace's files build on what came before the deleted commit
                    let mut previous: Option<Commit> = None;
                    for branch_commit in BranchCommits::filter_by_branch_id(&branch.branch_id).exec(db).await? {
                        if deleted_commits.contains(&branch_commit.commit_id) { continue; }
                        let other = branch_commit.commit().exec(db).await?;
                        if other.creation_time >= commit.creation_time { continue; }
                        if previous.as_ref().is_none_or(|previous| other.creation_time > previous.creation_time) {
                            previous = Some(other);
                        }
                    }

                    match previous {
                        Some(previous) => return Ok(Parent::Commit(previous.commit_id)),
                        None => Parent::Branch(branch.branch_id),
                    }
                },
                Parent::Branch(branch_id) => {
                    if !deleted_branches.contains(&branch_id) { return Ok(Parent::Branch(branch_id)); }

                    let Some(branch_parent) = BranchParents::filter_by_branch_id(&branch_id).first().exec(db).await? else {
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
    pub parent: Parent,
    #[belongs_to(references = branch_id)]
    #[serde(skip_serializing, default)]
    pub branch: toasty::Deferred<Branch>,
}
