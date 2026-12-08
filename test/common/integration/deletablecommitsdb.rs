//! `FindCommitsAndDisplayData::deletable_commit_ids`, which the GUI uses to offer deleting a commit, agrees with
//! `CommitId::get_delete_blocker`, which the server and the client's `delete_commit` check before deleting one. The
//! first works from what `find_commits_and_display_data` loads, the second queries the database, and both say a commit
//! can go when it's the latest on its branch, no branch was made from it, nothing merged from it and it holds no lock.
//!
//! The histories are built in a repository on disk, so the GUI's loader reads them as it reads a workspace's, and only
//! through changes the server allows: commits after a branch's latest, merges from another branch, branches made from
//! a commit or a branch, locks and their release, and deleting commits and branches their blockers let go.

use std::collections::{BTreeMap, BTreeSet};

use common::{
    client::findcommits::find_commits_and_display_data,
    db::{
        branch::BranchId,
        commit::{Commit, CommitId},
        lock::{Lock, LockId},
        onetomany::branchparents::Parent,
    },
    testing::{TestRepo, Tree},
};
use proptest::prelude::*;
use tempfile::TempDir;

/// One step of building a history. Indexes wrap around what exists at that point; a step with nothing to act on, or
/// one the server would refuse, is skipped.
#[derive(Debug, Clone)]
enum Step {
    /// A commit on a branch, after its latest
    Commit { branch: usize },
    /// A commit on a branch merging from a commit on another branch
    Merge { branch: usize, from: usize },
    /// A branch made from a commit
    BranchFromCommit { commit: usize },
    /// A branch made from a branch
    BranchFromBranch { branch: usize },
    /// A lock retained by a commit, toward a branch
    RetainedLock { commit: usize, destination: usize },
    /// A lock held by a workspace on a branch (no commit holds it), toward a branch
    Lock { holder: usize, destination: usize },
    /// Releasing a lock
    Release { lock: usize },
    /// Deleting a commit, if `get_delete_blocker` lets it go
    DeleteCommit { commit: usize },
    /// Deleting a branch, if its `get_delete_blocker` lets it go
    DeleteBranch { branch: usize },
}

/// A repository on disk, so `find_commits_and_display_data` can open it as a workspace's
struct Repo {
    repo: TestRepo,
    dir: TempDir,
    /// The branches and commits that exist, in the order they were made, and the branch each commit is on
    branches: Vec<BranchId>,
    commits: Vec<(CommitId, BranchId)>,
    locks: Vec<LockId>,
}

impl Repo {
    async fn new() -> Result<Self, anyhow::Error> {
        let dir = tempfile::tempdir()?;
        let repo = TestRepo::in_workspace(dir.path()).await?;
        let branches = vec![repo.main];
        Ok(Repo { repo, dir, branches, commits: vec![], locks: vec![] })
    }

    fn branch(&self, index: usize) -> BranchId {
        self.branches[index % self.branches.len()]
    }

    fn commit(&self, index: usize) -> Option<(CommitId, BranchId)> {
        (!self.commits.is_empty()).then(|| self.commits[index % self.commits.len()])
    }

    async fn apply(&mut self, step: &Step) -> Result<(), anyhow::Error> {
        let tree = Tree::new().file("a.txt", self.commits.len().to_string());
        match *step {
            Step::Commit { branch } => {
                let branch = self.branch(branch);
                let commit_id = self.repo.commit(branch, &tree).await?;
                self.commits.push((commit_id, branch));
            },
            Step::Merge { branch, from } => {
                let branch = self.branch(branch);
                let Some((from, from_branch)) = self.commit(from) else { return Ok(()) };
                if from_branch == branch { return Ok(()); }
                let commit_id = self.repo.merge_commit(branch, from, &tree).await?;
                self.commits.push((commit_id, branch));
            },
            Step::BranchFromCommit { commit } => {
                let Some((commit_id, _)) = self.commit(commit) else { return Ok(()) };
                let name = format!("b{}", self.branches.len());
                let branch = self.repo.branch(&name, Parent::Commit(commit_id)).await?;
                self.branches.push(branch);
            },
            Step::BranchFromBranch { branch } => {
                let parent = self.branch(branch);
                let name = format!("b{}", self.branches.len());
                let branch = self.repo.branch(&name, Parent::Branch(parent)).await?;
                self.branches.push(branch);
            },
            Step::RetainedLock { commit, destination } => {
                let Some((commit_id, _)) = self.commit(commit) else { return Ok(()) };
                let destination = self.branch(destination);
                let lock_id = self.repo.retained_lock("a.txt", destination, commit_id).await?;
                self.locks.push(lock_id);
            },
            Step::Lock { holder, destination } => {
                let (holder, destination) = (self.branch(holder), self.branch(destination));
                let lock_id = self.repo.lock("a.txt", destination, holder).await?;
                self.locks.push(lock_id);
            },
            Step::Release { lock } => {
                if self.locks.is_empty() { return Ok(()); }
                let lock_id = self.locks.remove(lock % self.locks.len());
                Lock::filter_by_lock_id(lock_id).delete().exec(&mut self.repo.db).await?;
            },
            Step::DeleteCommit { commit } => {
                let Some((commit_id, _)) = self.commit(commit) else { return Ok(()) };
                if commit_id.get_delete_blocker(&mut self.repo.db).await?.is_some() { return Ok(()); }
                self.repo.delete_commit(commit_id).await?;
                self.commits.retain(|&(id, _)| id != commit_id);
            },
            Step::DeleteBranch { branch } => {
                let branch_id = self.branch(branch);
                if branch_id.get_delete_blocker(&mut self.repo.db).await?.is_some() { return Ok(()); }
                self.repo.delete_branch(branch_id).await?;
                self.branches.retain(|&id| id != branch_id);
            },
        }
        Ok(())
    }

    /// Checks that the two agree on every commit, and returns the deletable ones
    async fn check(&mut self) -> Result<BTreeSet<CommitId>, anyhow::Error> {
        let data = find_commits_and_display_data(self.dir.path()).await?;
        let deletable = data.deletable_commit_ids().into_iter().collect::<BTreeSet<_>>();

        // The loader sees every commit, each on its branch
        let loaded = data.commits.iter()
            .map(|cdd| (cdd.commit.commit_id, cdd.branch.branch_id))
            .collect::<BTreeMap<_, _>>();
        let expected = self.commits.iter().copied().collect::<BTreeMap<_, _>>();
        anyhow::ensure!(loaded == expected, "loaded commits {loaded:?}, expected {expected:?}");
        anyhow::ensure!(data.commits.len() == loaded.len(), "a commit was loaded twice: {:?}", data.commits);

        let mut blockers = BTreeMap::new();
        for commit in Commit::all().exec(&mut self.repo.db).await? {
            blockers.insert(commit.commit_id, commit.commit_id.get_delete_blocker(&mut self.repo.db).await?);
        }
        let can_go = blockers.iter().filter(|(_, blocker)| blocker.is_none()).map(|(&commit_id, _)| commit_id).collect::<BTreeSet<_>>();
        anyhow::ensure!(deletable == can_go, "deletable_commit_ids gave {deletable:?}, get_delete_blocker {blockers:?}");

        Ok(deletable)
    }
}

/// Builds the history from `steps` and checks the two agree on it. The property's shrinking finds the shortest list of
/// steps that fails, so checking after each step would add nothing but time.
async fn agree_on(steps: &[Step]) -> Result<BTreeSet<CommitId>, anyhow::Error> {
    let mut repo = Repo::new().await?;
    for step in steps {
        repo.apply(step).await?;
    }
    repo.check().await
}

fn ids(ids: &[u64]) -> BTreeSet<CommitId> {
    ids.iter().copied().map(CommitId).collect()
}

/// Commit IDs start at 0 and go up by one, so with no deletes the n-th commit made is `CommitId(n)`.
#[tokio::test]
async fn a_linear_history() -> Result<(), anyhow::Error> {
    assert_eq!(agree_on(&[]).await?, ids(&[]));
    assert_eq!(agree_on(&[Step::Commit { branch: 0 }, Step::Commit { branch: 0 }, Step::Commit { branch: 0 }]).await?, ids(&[2]));
    Ok(())
}

/// Deleting the latest commit makes the one before it the latest, on both sides
#[tokio::test]
async fn deleting_the_latest_frees_the_one_before() -> Result<(), anyhow::Error> {
    let steps = [Step::Commit { branch: 0 }, Step::Commit { branch: 0 }, Step::Commit { branch: 0 }, Step::DeleteCommit { commit: 2 }, Step::DeleteCommit { commit: 1 }];
    assert_eq!(agree_on(&steps).await?, ids(&[0]));
    Ok(())
}

/// A branch made from a commit keeps it until the branch is deleted
#[tokio::test]
async fn a_branch_made_from_a_commit_then_deleted() -> Result<(), anyhow::Error> {
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromCommit { commit: 0 }];
    assert_eq!(agree_on(&steps).await?, ids(&[]));
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromCommit { commit: 0 }, Step::DeleteBranch { branch: 1 }];
    assert_eq!(agree_on(&steps).await?, ids(&[0]));
    Ok(())
}

/// A branch made from a branch starts where that branch starts, so it keeps none of its commits
#[tokio::test]
async fn a_branch_made_from_a_branch() -> Result<(), anyhow::Error> {
    // main: 0, b1 from 0: 1, b2 from b1: 2 (after 0, b1's start)
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromCommit { commit: 0 }, Step::Commit { branch: 1 }, Step::BranchFromBranch { branch: 1 }, Step::Commit { branch: 2 }];
    assert_eq!(agree_on(&steps).await?, ids(&[1, 2]));
    Ok(())
}

/// A merge keeps the commit merged from until the merge commit is deleted
#[tokio::test]
async fn merged_from_until_the_merge_is_deleted() -> Result<(), anyhow::Error> {
    // main: 0 ← 2 (merging 1), b1 from 0: 1
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromCommit { commit: 0 }, Step::Commit { branch: 1 }, Step::Merge { branch: 0, from: 1 }];
    assert_eq!(agree_on(&steps).await?, ids(&[2]));
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromCommit { commit: 0 }, Step::Commit { branch: 1 }, Step::Merge { branch: 0, from: 1 }, Step::DeleteCommit { commit: 2 }];
    assert_eq!(agree_on(&steps).await?, ids(&[1]));
    Ok(())
}

/// Only a lock a commit retains keeps it, and only until it's released
#[tokio::test]
async fn locks() -> Result<(), anyhow::Error> {
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromBranch { branch: 0 }, Step::Lock { holder: 0, destination: 1 }];
    assert_eq!(agree_on(&steps).await?, ids(&[0]));
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromBranch { branch: 0 }, Step::RetainedLock { commit: 0, destination: 1 }];
    assert_eq!(agree_on(&steps).await?, ids(&[]));
    let steps = [Step::Commit { branch: 0 }, Step::BranchFromBranch { branch: 0 }, Step::RetainedLock { commit: 0, destination: 1 }, Step::Release { lock: 0 }];
    assert_eq!(agree_on(&steps).await?, ids(&[0]));
    Ok(())
}

fn any_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => any::<usize>().prop_map(|branch| Step::Commit { branch }),
        2 => (any::<usize>(), any::<usize>()).prop_map(|(branch, from)| Step::Merge { branch, from }),
        2 => any::<usize>().prop_map(|commit| Step::BranchFromCommit { commit }),
        1 => any::<usize>().prop_map(|branch| Step::BranchFromBranch { branch }),
        1 => (any::<usize>(), any::<usize>()).prop_map(|(commit, destination)| Step::RetainedLock { commit, destination }),
        1 => (any::<usize>(), any::<usize>()).prop_map(|(holder, destination)| Step::Lock { holder, destination }),
        1 => any::<usize>().prop_map(|lock| Step::Release { lock }),
        3 => any::<usize>().prop_map(|commit| Step::DeleteCommit { commit }),
        1 => any::<usize>().prop_map(|branch| Step::DeleteBranch { branch }),
    ]
}

proptest! {
    // Each case builds a repository on disk and checks after every step, so fewer cases than the default
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn deletable_agrees_with_the_delete_blocker(steps in prop::collection::vec(any_step(), 0..30)) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        if let Err(err) = runtime.block_on(agree_on(&steps)) {
            prop_assert!(false, "{err:#}");
        }
    }
}
