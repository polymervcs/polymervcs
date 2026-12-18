//! `Parent`, what a branch was made from and what a workspace works from: a branch (its start) or a commit.
//!
//! - `get_commit_id`, the commit a commit from the parent follows, which the server stores as its parent.
//! - `get_commit_blocker`, which stops a commit from a parent that another commit on its branch already follows, so a
//!   branch's history never forks. The server and the client's `commit` check it first.
//! - `get_surviving`, where a workspace goes when a sync (or the client's `delete_commit`) deletes the commit or branch
//!   it's on. It reads the rows of the deleted commits and branches, so it runs before they go: the tests here leave
//!   them in place and pass the deleted IDs, as its callers do.

use std::collections::HashSet;

use common::{
    db::{
        branch::BranchId,
        commit::CommitId,
        onetomany::{branchcommits::BranchCommits, branchparents::{CommitBlocker, Parent}},
    },
    testing::{TestRepo, Tree},
};

const SAME_PARENT: CommitBlocker = CommitBlocker::ParentAlreadyFollowed;

fn tree(contents: &str) -> Tree {
    Tree::new().file("a.txt", contents)
}

/// `Parent::get_commit_id`.
mod get_commit_id {
    use super::*;

    async fn commit_id(repo: &mut TestRepo, parent: Parent) -> Result<Option<CommitId>, anyhow::Error> {
        parent.get_commit_id(&mut repo.db).await
    }

    #[tokio::test]
    async fn a_commit_is_its_own() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;

        assert_eq!(commit_id(&mut repo, Parent::Commit(c1)).await?, Some(c1));
        assert_eq!(commit_id(&mut repo, Parent::Commit(c2)).await?, Some(c2));
        Ok(())
    }

    /// Nothing is read for a commit, so it needn't exist.
    #[tokio::test]
    async fn a_missing_commit_is_its_own() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;

        assert_eq!(commit_id(&mut repo, Parent::Commit(CommitId(99))).await?, Some(CommitId(99)));
        Ok(())
    }

    /// The root branch starts from nothing, whether or not it has commits: a commit from the branch itself is its first.
    #[tokio::test]
    async fn the_root_branch_has_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        assert_eq!(commit_id(&mut repo, Parent::Branch(main)).await?, None);

        repo.commit(main, &tree("1")).await?;
        assert_eq!(commit_id(&mut repo, Parent::Branch(main)).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_made_from_a_commit_starts_from_it() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        repo.commit(main, &tree("2")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.commit(feature, &tree("3")).await?;

        assert_eq!(commit_id(&mut repo, Parent::Branch(feature)).await?, Some(c1));
        Ok(())
    }

    /// Up through branches made from branches to the first made from a commit.
    #[tokio::test]
    async fn a_branch_of_a_branch_starts_where_that_branch_starts() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;
        let typo = repo.branch("typo", Parent::Branch(fix)).await?;

        assert_eq!(commit_id(&mut repo, Parent::Branch(fix)).await?, Some(c1));
        assert_eq!(commit_id(&mut repo, Parent::Branch(typo)).await?, Some(c1));
        Ok(())
    }

    /// Not at the branch's latest commit: a branch made from a branch starts where that branch starts.
    #[tokio::test]
    async fn a_branch_of_the_root_branch_starts_from_nothing() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(commit_id(&mut repo, Parent::Branch(feature)).await?, None);
        Ok(())
    }

    /// A missing branch has no `BranchParents` row, so it reads as a root branch.
    #[tokio::test]
    async fn a_missing_branch_has_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.delete_branch(feature).await?;

        assert_eq!(commit_id(&mut repo, Parent::Branch(BranchId(uuid::Uuid::from_u128(99)))).await?, None);
        assert_eq!(commit_id(&mut repo, Parent::Branch(feature)).await?, None);
        Ok(())
    }

    /// The commit a branch was made from is read, so once it's gone the branch starts from nothing. The server doesn't
    /// let a commit a branch was made from be deleted.
    #[tokio::test]
    async fn a_branch_made_from_a_deleted_commit_has_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.delete_commit(c1).await?;

        assert_eq!(commit_id(&mut repo, Parent::Branch(feature)).await?, None);
        Ok(())
    }
}

/// `Parent::get_commit_blocker`.
mod get_commit_blocker {
    use super::*;

    async fn blocker(repo: &mut TestRepo, parent: Parent) -> Result<Result<(), CommitBlocker>, anyhow::Error> {
        parent.get_commit_blocker(&mut repo.db).await
    }

    #[tokio::test]
    async fn the_root_branch_before_its_first_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        assert_eq!(blocker(&mut repo, Parent::Branch(main)).await?, Ok(()));
        Ok(())
    }

    /// Its first commit already follows nothing.
    #[tokio::test]
    async fn the_root_branch_after_its_first_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;

        assert_eq!(blocker(&mut repo, Parent::Branch(main)).await?, Err(SAME_PARENT));
        Ok(())
    }

    #[tokio::test]
    async fn only_the_latest_commit_on_a_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let c3 = repo.commit(main, &tree("3")).await?;

        assert_eq!(blocker(&mut repo, Parent::Commit(c1)).await?, Err(SAME_PARENT));
        assert_eq!(blocker(&mut repo, Parent::Commit(c2)).await?, Err(SAME_PARENT));
        assert_eq!(blocker(&mut repo, Parent::Commit(c3)).await?, Ok(()));
        Ok(())
    }

    /// Once the commit after it is deleted, a commit is the latest again.
    #[tokio::test]
    async fn the_commit_before_a_deleted_one() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.delete_commit(c2).await?;

        assert_eq!(blocker(&mut repo, Parent::Commit(c1)).await?, Ok(()));

        repo.delete_commit(c1).await?;
        assert_eq!(blocker(&mut repo, Parent::Branch(main)).await?, Ok(()));
        Ok(())
    }

    /// A merge commit follows the branch's latest commit, not the one merged from.
    #[tokio::test]
    async fn a_merge_commit_follows_the_latest_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let f1 = repo.commit(feature, &tree("f")).await?;
        let merge = repo.merge_commit(main, f1, &tree("f")).await?;

        assert_eq!(blocker(&mut repo, Parent::Commit(c1)).await?, Err(SAME_PARENT));
        assert_eq!(blocker(&mut repo, Parent::Commit(merge)).await?, Ok(()));
        assert_eq!(blocker(&mut repo, Parent::Commit(f1)).await?, Ok(()));
        Ok(())
    }

    /// A branch made from a commit forks off it, so neither branch's commits block the other's.
    #[tokio::test]
    async fn commits_on_other_branches_with_the_same_parent_dont_count() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let bugfix = repo.branch("bugfix", Parent::Commit(c1)).await?;

        // Before main has another commit, then with commits on main and one of the two branches
        assert_eq!(blocker(&mut repo, Parent::Commit(c1)).await?, Ok(()));
        assert_eq!(blocker(&mut repo, Parent::Branch(feature)).await?, Ok(()));

        repo.commit(main, &tree("2")).await?;
        repo.commit(feature, &tree("f")).await?;

        assert_eq!(blocker(&mut repo, Parent::Commit(c1)).await?, Err(SAME_PARENT));
        assert_eq!(blocker(&mut repo, Parent::Branch(feature)).await?, Err(SAME_PARENT));
        assert_eq!(blocker(&mut repo, Parent::Branch(bugfix)).await?, Ok(()));
        Ok(())
    }

    /// A branch of the root branch starts from nothing, like the root branch's first commit, which doesn't count.
    #[tokio::test]
    async fn a_branch_of_the_root_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(blocker(&mut repo, Parent::Branch(feature)).await?, Ok(()));

        let f1 = repo.commit(feature, &tree("f")).await?;
        assert_eq!(blocker(&mut repo, Parent::Branch(feature)).await?, Err(SAME_PARENT));
        assert_eq!(blocker(&mut repo, Parent::Commit(f1)).await?, Ok(()));
        Ok(())
    }

    /// The branch's own first commit follows the commit its parent branch was made from.
    #[tokio::test]
    async fn a_branch_of_a_branch_made_from_a_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.commit(feature, &tree("f")).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;

        assert_eq!(blocker(&mut repo, Parent::Branch(fix)).await?, Ok(()));

        repo.commit(fix, &tree("x")).await?;
        assert_eq!(blocker(&mut repo, Parent::Branch(fix)).await?, Err(SAME_PARENT));
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_or_deleted_branch_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let feature = repo.branch("feature", Parent::Branch(repo.main)).await?;
        repo.delete_branch(feature).await?;
        let missing = BranchId(uuid::Uuid::from_u128(99));

        for branch_id in [missing, feature] {
            let parent = Parent::Branch(branch_id);
            let err = blocker(&mut repo, parent.clone()).await.unwrap_err();
            assert_eq!(err.to_string(), format!("Parent {parent:?} has no branch"));
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_or_deleted_commit_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.delete_commit(c2).await?;

        for commit_id in [CommitId(99), c2] {
            let err = blocker(&mut repo, Parent::Commit(commit_id)).await.unwrap_err();
            assert_eq!(err.to_string(), format!("Parent Commit({commit_id:?}) has no branch"));
        }
        Ok(())
    }

    /// What it says: the message the server's refusal and the client's `commit` error carry.
    #[test]
    fn its_message() {
        let expected = "A commit on this branch already has this parent. Commit from the branch's latest commit or create a new branch";
        assert_eq!(SAME_PARENT.to_string(), expected);
        assert_eq!(anyhow::Error::from(SAME_PARENT).to_string(), expected);
    }
}

/// `Parent::get_surviving`.
mod get_surviving {
    use super::*;

    async fn surviving(repo: &mut TestRepo, parent: Parent, deleted_commits: &[CommitId], deleted_branches: &[BranchId]) -> Result<Parent, anyhow::Error> {
        let deleted_commits = deleted_commits.iter().copied().collect::<HashSet<_>>();
        let deleted_branches = deleted_branches.iter().copied().collect::<HashSet<_>>();
        parent.get_surviving(&mut repo.db, &deleted_commits, &deleted_branches).await
    }

    /// Whatever else is deleted, and even if it doesn't exist: only what's in the sets is looked up.
    #[tokio::test]
    async fn what_isnt_deleted_survives() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let missing = BranchId(uuid::Uuid::from_u128(99));

        assert_eq!(surviving(&mut repo, Parent::Commit(c1), &[], &[]).await?, Parent::Commit(c1));
        assert_eq!(surviving(&mut repo, Parent::Commit(c1), &[c2], &[feature]).await?, Parent::Commit(c1));
        assert_eq!(surviving(&mut repo, Parent::Branch(main), &[c1, c2], &[feature]).await?, Parent::Branch(main));
        assert_eq!(surviving(&mut repo, Parent::Branch(feature), &[c2], &[]).await?, Parent::Branch(feature));
        assert_eq!(surviving(&mut repo, Parent::Commit(CommitId(99)), &[c2], &[]).await?, Parent::Commit(CommitId(99)));
        assert_eq!(surviving(&mut repo, Parent::Branch(missing), &[], &[]).await?, Parent::Branch(missing));
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_commit_falls_back_to_the_one_before_it() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let c3 = repo.commit(main, &tree("3")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(c3), &[c3], &[]).await?, Parent::Commit(c2));
        Ok(())
    }

    /// Back past every deleted commit, to the latest survivor before them.
    #[tokio::test]
    async fn a_chain_of_deleted_commits_falls_back_to_the_last_survivor() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let c3 = repo.commit(main, &tree("3")).await?;
        let c4 = repo.commit(main, &tree("4")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(c4), &[c2, c3, c4], &[]).await?, Parent::Commit(c1));
        Ok(())
    }

    /// Not to the branch's latest surviving commit, which a deleted commit before it would make no sense to build on.
    #[tokio::test]
    async fn an_earlier_deleted_commit_falls_back_to_the_one_before_it() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.commit(main, &tree("3")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(c2), &[c2], &[]).await?, Parent::Commit(c1));
        Ok(())
    }

    #[tokio::test]
    async fn deleting_every_commit_on_the_root_branch_falls_back_to_the_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(c1), &[c1], &[]).await?, Parent::Branch(main));
        assert_eq!(surviving(&mut repo, Parent::Commit(c2), &[c1, c2], &[]).await?, Parent::Branch(main));
        Ok(())
    }

    /// The first commit on a branch made from a commit follows a commit on another branch, which the branch falls back
    /// to through itself, not the commit directly.
    #[tokio::test]
    async fn deleting_a_branchs_first_commit_falls_back_to_the_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let f1 = repo.commit(feature, &tree("f1")).await?;
        let f2 = repo.commit(feature, &tree("f2")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(f1), &[f1], &[]).await?, Parent::Branch(feature));
        assert_eq!(surviving(&mut repo, Parent::Commit(f2), &[f1, f2], &[]).await?, Parent::Branch(feature));
        Ok(())
    }

    /// The same for a branch made from a branch, whose first commit follows where that branch starts.
    #[tokio::test]
    async fn deleting_the_first_commit_on_a_branch_of_a_branch_falls_back_to_the_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let f1 = repo.commit(feature, &tree("f1")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(f1), &[f1], &[]).await?, Parent::Branch(feature));
        Ok(())
    }

    /// To the commit before on its own branch, not the one merged from.
    #[tokio::test]
    async fn a_deleted_merge_commit_falls_back_to_the_one_before_it() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let f1 = repo.commit(feature, &tree("f")).await?;
        let merge = repo.merge_commit(main, f1, &tree("f")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(merge), &[merge], &[]).await?, Parent::Commit(c1));
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_branch_falls_back_to_the_commit_it_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        repo.commit(main, &tree("2")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;

        assert_eq!(surviving(&mut repo, Parent::Branch(feature), &[], &[feature]).await?, Parent::Commit(c1));
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_branch_falls_back_to_the_branch_it_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(surviving(&mut repo, Parent::Branch(feature), &[], &[feature]).await?, Parent::Branch(main));
        Ok(())
    }

    /// A sync that deletes a branch has deleted its commits too, since a branch with commits can't be deleted. A
    /// workspace on one of them goes back through them, the branch and what it was made from.
    #[tokio::test]
    async fn a_deleted_branch_and_its_commits_fall_back_to_what_it_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let f1 = repo.commit(feature, &tree("f1")).await?;
        let f2 = repo.commit(feature, &tree("f2")).await?;

        assert_eq!(surviving(&mut repo, Parent::Commit(f2), &[f1, f2], &[feature]).await?, Parent::Commit(c1));
        Ok(())
    }

    /// Up through every deleted branch to the first survivor.
    #[tokio::test]
    async fn a_chain_of_deleted_branches_falls_back_to_the_first_survivor() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;
        let typo = repo.branch("typo", Parent::Branch(fix)).await?;

        assert_eq!(surviving(&mut repo, Parent::Branch(typo), &[], &[fix, typo]).await?, Parent::Branch(feature));
        assert_eq!(surviving(&mut repo, Parent::Branch(typo), &[], &[feature, fix, typo]).await?, Parent::Commit(c1));
        Ok(())
    }

    /// Once the branch is gone, the commit it was made from can be deleted in the same sync, and that falls back too.
    #[tokio::test]
    async fn a_deleted_branch_whose_parent_commit_was_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let feature = repo.branch("feature", Parent::Commit(c2)).await?;

        assert_eq!(surviving(&mut repo, Parent::Branch(feature), &[c2], &[feature]).await?, Parent::Commit(c1));
        assert_eq!(surviving(&mut repo, Parent::Branch(feature), &[c1, c2], &[feature]).await?, Parent::Branch(main));
        Ok(())
    }

    /// The same, on a branch made from a commit on a deleted branch: everything back to `main`'s commit.
    #[tokio::test]
    async fn everything_back_to_the_root_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let f1 = repo.commit(feature, &tree("f1")).await?;
        let fix = repo.branch("fix", Parent::Commit(f1)).await?;
        let x1 = repo.commit(fix, &tree("x1")).await?;

        let deleted_commits = [f1, x1];
        let deleted_branches = [feature, fix];
        assert_eq!(surviving(&mut repo, Parent::Commit(x1), &deleted_commits, &deleted_branches).await?, Parent::Commit(c1));
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_root_branch_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        for parent in [Parent::Branch(main), Parent::Branch(feature)] {
            let err = surviving(&mut repo, parent, &[], &[main, feature]).await.unwrap_err();
            assert_eq!(err.to_string(), format!("Branch {main} was deleted and has no parent to fall back to"));
        }
        Ok(())
    }

    /// Also once every commit on it is deleted.
    #[tokio::test]
    async fn a_deleted_root_branch_with_deleted_commits_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;

        let err = surviving(&mut repo, Parent::Commit(c1), &[c1], &[main]).await.unwrap_err();
        assert_eq!(err.to_string(), format!("Branch {main} was deleted and has no parent to fall back to"));
        Ok(())
    }

    /// A deleted branch whose rows are already gone, so where it was made from can't be found.
    #[tokio::test]
    async fn a_deleted_branch_already_gone_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.delete_branch(feature).await?;

        let err = surviving(&mut repo, Parent::Branch(feature), &[], &[feature]).await.unwrap_err();
        assert_eq!(err.to_string(), format!("Branch {feature} was deleted and has no parent to fall back to"));
        Ok(())
    }

    /// A deleted commit whose rows are already gone, or that never existed.
    #[tokio::test]
    async fn a_deleted_commit_already_gone_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.delete_commit(c2).await?;

        for commit_id in [c2, CommitId(99)] {
            let err = surviving(&mut repo, Parent::Commit(commit_id), &[commit_id], &[]).await.unwrap_err();
            assert_eq!(err.to_string(), format!("Commit {commit_id:?} does not exist"));
        }
        Ok(())
    }

    /// A `Commit` row with no `BranchCommits` row, which neither the server nor a sync leaves.
    #[tokio::test]
    async fn a_deleted_commit_on_no_branch_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        BranchCommits::filter_by_commit_id(c1).delete().exec(&mut repo.db).await?;

        let err = surviving(&mut repo, Parent::Commit(c1), &[c1], &[]).await.unwrap_err();
        assert_eq!(err.to_string(), format!("Commit {c1:?} has no branch"));
        Ok(())
    }
}
