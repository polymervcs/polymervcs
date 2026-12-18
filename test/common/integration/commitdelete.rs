//! What stops a commit being deleted: `CommitId::get_delete_blocker`, which the server and the client's
//! `delete_commit` check first, and `CommitId::get_branch`, the branch a commit is on, which it starts from.
//!
//! A commit can be deleted only when it's the latest on its branch, no branch was made from it, nothing merged from it
//! and no lock is retained by it, so deleting it never changes another commit's history. When several of those hold,
//! the first in that order is given. Each reason's message is what the server sends and the client's error says.

use common::{
    db::{
        branch::BranchId,
        commit::{CommitDeleteBlocker, CommitId},
        lock::{Lock, LockId, LockType},
        onetomany::{branchcommits::BranchCommits, branchparents::Parent},
    },
    testing::{TestRepo, Tree},
};
use rstest::rstest;

const NOT_LATEST: CommitDeleteBlocker = CommitDeleteBlocker::NotLatest;
const CHILDREN: CommitDeleteBlocker = CommitDeleteBlocker::HasChildBranches;
const MERGED_FROM: CommitDeleteBlocker = CommitDeleteBlocker::MergedFrom;
const LOCKS: CommitDeleteBlocker = CommitDeleteBlocker::RetainsLocks;

fn tree(contents: &str) -> Tree {
    Tree::new().file("a.txt", contents)
}

async fn blocker(repo: &mut TestRepo, commit_id: CommitId) -> Result<Result<(), CommitDeleteBlocker>, anyhow::Error> {
    commit_id.get_delete_blocker(&mut repo.db).await
}

async fn release_lock(repo: &mut TestRepo, lock_id: LockId) -> Result<(), anyhow::Error> {
    Ok(Lock::filter_by_lock_id(lock_id).delete().exec(&mut repo.db).await?)
}

/// `CommitId::get_branch`: the branch whose `BranchCommits` row has the commit.
mod get_branch {
    use super::*;

    async fn branch_of(repo: &mut TestRepo, commit_id: CommitId) -> Result<Option<BranchId>, anyhow::Error> {
        Ok(CommitId::get_branch(&mut repo.db, &commit_id).await?.map(|branch| branch.branch_id))
    }

    #[tokio::test]
    async fn a_commit_on_the_root_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;

        let branch = CommitId::get_branch(&mut repo.db, &c2).await?.expect("c2 is on a branch");
        assert_eq!(branch.branch_id, main);
        assert_eq!(branch.name, "main");
        assert_eq!(branch_of(&mut repo, c1).await?, Some(main));
        Ok(())
    }

    /// Its own branch, not the branch of the commit it was made from.
    #[tokio::test]
    async fn a_commit_on_a_branch_made_from_a_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let c2 = repo.commit(feature, &tree("2")).await?;

        assert_eq!(branch_of(&mut repo, c1).await?, Some(main));
        assert_eq!(branch_of(&mut repo, c2).await?, Some(feature));
        Ok(())
    }

    /// A merge commit is on the branch merged into, not the one merged from.
    #[tokio::test]
    async fn a_merge_commit_is_on_the_branch_merged_into() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let c2 = repo.commit(feature, &tree("2")).await?;
        let merge = repo.merge_commit(main, c2, &tree("2")).await?;

        assert_eq!(branch_of(&mut repo, merge).await?, Some(main));
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_commit_is_on_no_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;

        assert_eq!(branch_of(&mut repo, CommitId(99)).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_commit_is_on_no_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.delete_commit(c2).await?;

        assert_eq!(branch_of(&mut repo, c2).await?, None);
        Ok(())
    }

    /// A `Commit` row with no `BranchCommits` row, which neither the server nor a sync leaves.
    #[tokio::test]
    async fn a_commit_with_no_branch_commits_row_is_on_no_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        BranchCommits::filter_by_commit_id(c1).delete().exec(&mut repo.db).await?;

        assert_eq!(branch_of(&mut repo, c1).await?, None);
        Ok(())
    }
}

/// `CommitId::get_delete_blocker`.
mod delete_blocker {
    use super::*;

    #[tokio::test]
    async fn a_lone_commit_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;

        assert_eq!(blocker(&mut repo, c1).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn only_the_latest_commit_on_a_branch_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let c3 = repo.commit(main, &tree("3")).await?;

        assert_eq!(blocker(&mut repo, c1).await?, Err(NOT_LATEST));
        assert_eq!(blocker(&mut repo, c2).await?, Err(NOT_LATEST));
        assert_eq!(blocker(&mut repo, c3).await?, Ok(()));
        Ok(())
    }

    /// Deleting commits from the end one at a time.
    #[tokio::test]
    async fn the_commit_before_a_deleted_latest_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let c3 = repo.commit(main, &tree("3")).await?;

        repo.delete_commit(c3).await?;
        assert_eq!(blocker(&mut repo, c1).await?, Err(NOT_LATEST));
        assert_eq!(blocker(&mut repo, c2).await?, Ok(()));

        repo.delete_commit(c2).await?;
        assert_eq!(blocker(&mut repo, c1).await?, Ok(()));
        Ok(())
    }

    /// Latest means latest on its own branch: commits on other branches, made later, don't count.
    #[tokio::test]
    async fn the_latest_commit_on_each_branch_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let m1 = repo.commit(main, &tree("m1")).await?;
        let f1 = repo.commit(feature, &tree("f1")).await?;
        let f2 = repo.commit(feature, &tree("f2")).await?;

        assert_eq!(blocker(&mut repo, m1).await?, Ok(()));
        assert_eq!(blocker(&mut repo, f1).await?, Err(NOT_LATEST));
        assert_eq!(blocker(&mut repo, f2).await?, Ok(()));
        Ok(())
    }

    /// A branch made from a commit starts with that commit as its parent, but the commit stays its own branch's, and
    /// the branch's first commit is its latest.
    #[tokio::test]
    async fn a_commit_a_branch_was_made_from_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;

        assert_eq!(blocker(&mut repo, c1).await?, Err(CHILDREN));

        let c2 = repo.commit(feature, &tree("2")).await?;
        assert_eq!(blocker(&mut repo, c1).await?, Err(CHILDREN));
        assert_eq!(blocker(&mut repo, c2).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn a_commit_whose_branch_was_deleted_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.delete_branch(feature).await?;

        assert_eq!(blocker(&mut repo, c1).await?, Ok(()));
        Ok(())
    }

    /// Only a branch made from this commit counts: not one made from another commit, nor one made from the branch
    /// itself (which starts where the branch starts, whatever its commits).
    #[tokio::test]
    async fn branches_made_from_elsewhere_dont_count() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.branch("from_c1", Parent::Commit(c1)).await?;
        repo.branch("from_main", Parent::Branch(main)).await?;

        assert_eq!(blocker(&mut repo, c2).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn a_commit_merged_from_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let f1 = repo.commit(feature, &tree("2")).await?;
        let merge = repo.merge_commit(main, f1, &tree("2")).await?;

        assert_eq!(blocker(&mut repo, f1).await?, Err(MERGED_FROM));
        // The merge commit itself is free to go, and once it has gone, so is the commit it merged.
        assert_eq!(blocker(&mut repo, merge).await?, Ok(()));
        repo.delete_commit(merge).await?;
        assert_eq!(blocker(&mut repo, f1).await?, Ok(()));
        Ok(())
    }

    /// Every merge from it counts, whichever branch it went into.
    #[tokio::test]
    async fn a_commit_merged_into_several_branches_cant_be_deleted_until_every_merge_goes() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let other = repo.branch("other", Parent::Branch(main)).await?;
        let f1 = repo.commit(feature, &tree("2")).await?;
        let into_main = repo.merge_commit(main, f1, &tree("2")).await?;
        let into_other = repo.merge_commit(other, f1, &tree("2")).await?;

        repo.delete_commit(into_main).await?;
        assert_eq!(blocker(&mut repo, f1).await?, Err(MERGED_FROM));
        repo.delete_commit(into_other).await?;
        assert_eq!(blocker(&mut repo, f1).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn a_commit_retaining_a_lock_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let f1 = repo.commit(feature, &tree("1")).await?;
        let lock = repo.retained_lock("a.png", main, f1).await?;

        assert_eq!(blocker(&mut repo, f1).await?, Err(LOCKS));
        release_lock(&mut repo, lock).await?;
        assert_eq!(blocker(&mut repo, f1).await?, Ok(()));
        Ok(())
    }

    /// Any lock naming the commit as its holder counts, whatever its type.
    #[tokio::test]
    async fn a_locked_lock_naming_the_commit_counts_too() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let f1 = repo.commit(feature, &tree("1")).await?;
        let lock = repo.retained_lock("a.png", main, f1).await?;
        Lock::update_by_lock_id(lock).lock_type(LockType::Locked).exec(&mut repo.db).await?;

        assert_eq!(blocker(&mut repo, f1).await?, Err(LOCKS));
        Ok(())
    }

    /// Locks held by its branch (with no commit), and locks retained by other commits, don't count.
    #[tokio::test]
    async fn other_locks_dont_count() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let f1 = repo.commit(feature, &tree("1")).await?;
        let f2 = repo.commit(feature, &tree("2")).await?;
        repo.retained_lock("a.png", main, f1).await?;
        repo.lock("b.png", main, feature).await?;
        repo.lock("c.png", feature, main).await?;

        assert_eq!(blocker(&mut repo, f2).await?, Ok(()));
        Ok(())
    }

    /// The server checks the commit exists before asking; the client's `delete_commit` doesn't, so a commit deleted
    /// by someone else since the GUI listed it gives this error.
    #[tokio::test]
    async fn a_missing_commit_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;

        let err = blocker(&mut repo, CommitId(99)).await.unwrap_err();

        assert_eq!(err.to_string(), "Commit CommitId(99) has no branch");
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_commit_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.delete_commit(c2).await?;

        let err = blocker(&mut repo, c2).await.unwrap_err();

        assert_eq!(err.to_string(), format!("Commit {c2:?} has no branch"));
        Ok(())
    }

    /// Gives a commit on `feature` every reason from `first` on, and none before it: 0 for every reason, 4 for none.
    async fn commit_with_reasons_from(repo: &mut TestRepo, first: usize) -> Result<CommitId, anyhow::Error> {
        let main = repo.main;
        repo.commit(main, &tree("m1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let commit_id = repo.commit(feature, &tree("f1")).await?;

        if first == 0 {
            repo.commit(feature, &tree("f2")).await?;
        }
        if first <= 1 {
            repo.branch("fix", Parent::Commit(commit_id)).await?;
        }
        if first <= 2 {
            repo.merge_commit(main, commit_id, &tree("f1")).await?;
        }
        if first <= 3 {
            repo.retained_lock("a.png", main, commit_id).await?;
        }

        Ok(commit_id)
    }

    #[rstest]
    #[case::every_reason(0, Err(NOT_LATEST))]
    #[case::from_children(1, Err(CHILDREN))]
    #[case::from_merged_from(2, Err(MERGED_FROM))]
    #[case::from_locks(3, Err(LOCKS))]
    #[case::none(4, Ok(()))]
    #[tokio::test]
    async fn the_first_reason_wins(#[case] first: usize, #[case] expected: Result<(), CommitDeleteBlocker>) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let commit_id = commit_with_reasons_from(&mut repo, first).await?;

        assert_eq!(blocker(&mut repo, commit_id).await?, expected);
        Ok(())
    }
}

/// What each reason says: the message the server's refusal and the client's `delete_commit` error carry.
mod messages {
    use super::*;

    #[rstest]
    #[case::not_latest(NOT_LATEST, "Only the latest commit on a branch can be deleted")]
    #[case::children(CHILDREN, "This commit has branches created from it and cannot be deleted")]
    #[case::merged_from(MERGED_FROM, "This commit has been merged from and cannot be deleted")]
    #[case::locks(LOCKS, "File locks are retained by this commit, so they must be removed before it can be deleted")]
    fn each_reason(#[case] blocker: CommitDeleteBlocker, #[case] expected: &str) {
        assert_eq!(blocker.to_string(), expected);
        assert_eq!(anyhow::Error::from(blocker).to_string(), expected);
    }
}
