//! What stops a branch being deleted: `BranchId::get_delete_blocker`, which the server checks before deleting one, and
//! the client's `get_branch_delete_blocker` and `find_branch_delete_blockers`, which also refuse the branch the
//! workspace is on and which the GUI uses to say why a branch can't be deleted.
//!
//! A branch can be deleted only when it isn't the root, has no commits, no branch was made from it, no lock rule applies
//! to it and no file is locked on or toward it. When several of those hold, the first in that order is given. Each
//! reason's message is what the server sends and the GUI shows.

use std::collections::HashMap;

use common::{
    client::{
        branch::{WorkspaceBranchDeleteBlocker, get_branch_delete_blocker},
        findbranches::find_branch_delete_blockers,
    },
    db::{
        branch::{BranchDeleteBlocker, BranchId},
        lock::{Lock, LockId},
        lockrule::{LockRule, LockRuleId},
        manytomany::lockruledestinations::LockRuleDestinations,
        onetomany::branchparents::Parent,
    },
    testing::{TestRepo, Tree},
};
use rstest::rstest;

const ROOT: BranchDeleteBlocker = BranchDeleteBlocker::Root;
const COMMITS: BranchDeleteBlocker = BranchDeleteBlocker::HasCommits;
const CHILDREN: BranchDeleteBlocker = BranchDeleteBlocker::HasChildBranches;
const LOCK_RULES: BranchDeleteBlocker = BranchDeleteBlocker::InLockRules;
const LOCKS: BranchDeleteBlocker = BranchDeleteBlocker::HasLocks;
const WORKSPACE: WorkspaceBranchDeleteBlocker = WorkspaceBranchDeleteBlocker::WorkspaceOnBranch;

fn tree(contents: &str) -> Tree {
    Tree::new().file("a.txt", contents)
}

async fn blocker(repo: &mut TestRepo, branch_id: BranchId) -> Result<Result<(), BranchDeleteBlocker>, anyhow::Error> {
    branch_id.get_delete_blocker(&mut repo.db).await
}

async fn client_blocker(repo: &mut TestRepo, working_parent: Parent, branch_id: BranchId) -> Result<Result<(), WorkspaceBranchDeleteBlocker>, anyhow::Error> {
    get_branch_delete_blocker(&mut repo.db, &working_parent, &branch_id).await
}

async fn remove_lock_rule(repo: &mut TestRepo, lock_rule_id: LockRuleId) -> Result<(), anyhow::Error> {
    LockRuleDestinations::filter_by_lock_rule_id(lock_rule_id).delete().exec(&mut repo.db).await?;
    LockRule::filter_by_lock_rule_id(lock_rule_id).delete().exec(&mut repo.db).await?;
    Ok(())
}

async fn release_lock(repo: &mut TestRepo, lock_id: LockId) -> Result<(), anyhow::Error> {
    Ok(Lock::filter_by_lock_id(lock_id).delete().exec(&mut repo.db).await?)
}

mod delete_blocker {
    use super::*;

    #[tokio::test]
    async fn a_new_branch_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    /// Its parent commit doesn't count as one of its own commits.
    #[tokio::test]
    async fn a_new_branch_made_from_a_commit_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn the_root_branch_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        assert_eq!(blocker(&mut repo, main).await?, Err(ROOT));
        Ok(())
    }

    /// A branch with no parent reads as the root, and so does one that isn't there. The server checks the branch
    /// exists before asking.
    #[tokio::test]
    async fn a_missing_branch_reads_as_the_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;

        assert_eq!(blocker(&mut repo, BranchId::default()).await?, Err(ROOT));
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_branch_reads_as_the_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.delete_branch(feature).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Err(ROOT));
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_with_commits_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.commit(feature, &tree("1")).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Err(COMMITS));
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_whose_commits_were_all_deleted_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let c1 = repo.commit(feature, &tree("1")).await?;
        let c2 = repo.commit(feature, &tree("2")).await?;
        repo.delete_commit(c2).await?;
        assert_eq!(blocker(&mut repo, feature).await?, Err(COMMITS));

        repo.delete_commit(c1).await?;
        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_with_a_child_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.branch("fix", Parent::Branch(feature)).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Err(CHILDREN));
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_whose_child_was_deleted_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;
        repo.delete_branch(fix).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    /// Only the branch's own children count, not a sibling's.
    #[tokio::test]
    async fn a_siblings_child_doesnt_count() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let other = repo.branch("other", Parent::Branch(main)).await?;
        repo.branch("fix", Parent::Branch(other)).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        assert_eq!(blocker(&mut repo, other).await?, Err(CHILDREN));
        Ok(())
    }

    #[rstest]
    #[case::the_only_destination(&["feature"])]
    #[case::one_of_several_destinations(&["main", "feature", "other"])]
    #[tokio::test]
    async fn a_branch_a_lock_rule_applies_to_cant_be_deleted(#[case] destinations: &[&str]) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let other = repo.branch("other", Parent::Branch(main)).await?;
        let destinations = destinations.iter()
            .map(|name| match *name {
                "main" => main,
                "feature" => feature,
                _ => other,
            })
            .collect::<Vec<_>>();
        repo.lock_rule("*.png", &destinations, &[]).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Err(LOCK_RULES));
        Ok(())
    }

    /// A rule's excluded branches are names it skips, not branches it applies to.
    #[rstest]
    #[case::another_branch(&[])]
    #[case::another_branch_excluding_this_one(&["main/feature"])]
    #[tokio::test]
    async fn a_lock_rule_toward_another_branch_doesnt_count(#[case] excluded_branches: &[&str]) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let other = repo.branch("other", Parent::Branch(main)).await?;
        repo.lock_rule("*.png", &[other], excluded_branches).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_whose_lock_rule_was_removed_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let lock_rule_id = repo.lock_rule("*.png", &[feature], &[]).await?;
        remove_lock_rule(&mut repo, lock_rule_id).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    /// Locked by a workspace on the branch, toward another branch.
    #[tokio::test]
    async fn a_branch_holding_a_lock_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.lock("a.png", main, feature).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Err(LOCKS));
        Ok(())
    }

    /// Locked toward the branch, by a workspace on another branch.
    #[tokio::test]
    async fn a_branch_a_file_is_locked_toward_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.lock("a.png", feature, main).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Err(LOCKS));
        Ok(())
    }

    /// A lock a commit on another branch keeps toward this one, until it's merged.
    #[tokio::test]
    async fn a_branch_a_retained_lock_is_toward_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.retained_lock("a.png", feature, c1).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Err(LOCKS));
        Ok(())
    }

    #[tokio::test]
    async fn locks_between_other_branches_dont_count() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let other = repo.branch("other", Parent::Branch(main)).await?;
        repo.lock("a.png", main, other).await?;
        repo.lock("b.png", other, main).await?;

        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_whose_locks_were_released_can_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let held = repo.lock("a.png", main, feature).await?;
        let toward = repo.lock("b.png", feature, main).await?;
        release_lock(&mut repo, held).await?;
        assert_eq!(blocker(&mut repo, feature).await?, Err(LOCKS));

        release_lock(&mut repo, toward).await?;
        assert_eq!(blocker(&mut repo, feature).await?, Ok(()));
        Ok(())
    }

    /// Gives a branch every reason from `first` on, and none before it. `first` is 0 for the root branch (`main`), and
    /// 5 for none at all.
    async fn branch_with_reasons_from(repo: &mut TestRepo, first: usize) -> Result<BranchId, anyhow::Error> {
        let main = repo.main;
        let branch_id = match first {
            0 => main,
            _ => repo.branch("feature", Parent::Branch(main)).await?,
        };
        let other = match first {
            0 => repo.branch("other", Parent::Branch(main)).await?,
            _ => main,
        };

        if first <= 1 {
            repo.commit(branch_id, &tree("1")).await?;
        }
        if first <= 2 {
            repo.branch("fix", Parent::Branch(branch_id)).await?;
        }
        if first <= 3 {
            repo.lock_rule("*.png", &[branch_id], &[]).await?;
        }
        if first <= 4 {
            repo.lock("a.png", branch_id, other).await?;
        }

        Ok(branch_id)
    }

    #[rstest]
    #[case::every_reason(0, Err(ROOT))]
    #[case::from_commits(1, Err(COMMITS))]
    #[case::from_children(2, Err(CHILDREN))]
    #[case::from_lock_rules(3, Err(LOCK_RULES))]
    #[case::from_locks(4, Err(LOCKS))]
    #[case::none(5, Ok(()))]
    #[tokio::test]
    async fn the_first_reason_wins(#[case] first: usize, #[case] expected: Result<(), BranchDeleteBlocker>) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let branch_id = branch_with_reasons_from(&mut repo, first).await?;

        assert_eq!(blocker(&mut repo, branch_id).await?, expected);
        Ok(())
    }
}

/// `client::branch::get_branch_delete_blocker`: the branch the workspace is on, then the branch's own reasons.
mod client_delete_blocker {
    use super::*;

    #[tokio::test]
    async fn the_branch_the_workspace_is_on_cant_be_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(client_blocker(&mut repo, Parent::Branch(feature), feature).await?, Err(WORKSPACE));
        Ok(())
    }

    /// It comes before the branch's own reasons, the root's included.
    #[tokio::test]
    async fn the_workspace_comes_first() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.branch("fix", Parent::Branch(feature)).await?;
        repo.lock_rule("*.png", &[feature], &[]).await?;
        repo.lock("a.png", feature, main).await?;

        assert_eq!(client_blocker(&mut repo, Parent::Branch(feature), feature).await?, Err(WORKSPACE));
        assert_eq!(client_blocker(&mut repo, Parent::Branch(main), main).await?, Err(WORKSPACE));
        Ok(())
    }

    /// A workspace on one of the branch's commits leaves the branch's own reason, that it has commits.
    #[tokio::test]
    async fn a_workspace_on_one_of_its_commits_gives_its_own_reason() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let c1 = repo.commit(feature, &tree("1")).await?;

        assert_eq!(client_blocker(&mut repo, Parent::Commit(c1), feature).await?, Err(COMMITS.into()));
        Ok(())
    }

    #[tokio::test]
    async fn a_workspace_on_another_branch_gives_the_branchs_own_reason() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;

        assert_eq!(client_blocker(&mut repo, Parent::Branch(fix), feature).await?, Err(CHILDREN.into()));
        assert_eq!(client_blocker(&mut repo, Parent::Branch(feature), fix).await?, Ok(()));
        assert_eq!(client_blocker(&mut repo, Parent::Branch(fix), main).await?, Err(ROOT.into()));
        Ok(())
    }
}

/// `find_branch_delete_blockers`: every branch that can't be deleted, with why. Those that can are left out.
mod find_blockers {
    use super::*;

    async fn find(repo: &mut TestRepo, working_parent: Parent) -> Result<HashMap<BranchId, WorkspaceBranchDeleteBlocker>, anyhow::Error> {
        find_branch_delete_blockers(&mut repo.db, &working_parent).await
    }

    fn blockers(entries: &[(BranchId, WorkspaceBranchDeleteBlocker)]) -> HashMap<BranchId, WorkspaceBranchDeleteBlocker> {
        entries.iter().copied().collect()
    }

    #[tokio::test]
    async fn a_new_repository() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        assert_eq!(find(&mut repo, Parent::Branch(main)).await?, blockers(&[(main, WORKSPACE)]));
        Ok(())
    }

    /// Once `main` has a commit, the workspace is on the commit and `main` is just the root.
    #[tokio::test]
    async fn a_workspace_on_a_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;

        assert_eq!(find(&mut repo, Parent::Commit(c1)).await?, blockers(&[(main, ROOT.into())]));
        Ok(())
    }

    #[tokio::test]
    async fn every_reason() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let committed = repo.branch("committed", Parent::Branch(main)).await?;
        repo.commit(committed, &tree("1")).await?;
        let parent = repo.branch("parent", Parent::Branch(main)).await?;
        let child = repo.branch("child", Parent::Branch(parent)).await?;
        let ruled = repo.branch("ruled", Parent::Branch(main)).await?;
        repo.lock_rule("*.png", &[ruled], &[]).await?;
        let locked = repo.branch("locked", Parent::Branch(main)).await?;
        repo.lock("a.png", locked, main).await?;
        let current = repo.branch("current", Parent::Branch(main)).await?;
        let free = repo.branch("free", Parent::Branch(main)).await?;
        let deleted = repo.branch("deleted", Parent::Branch(main)).await?;
        repo.delete_branch(deleted).await?;

        let found = find(&mut repo, Parent::Branch(current)).await?;

        assert_eq!(found, blockers(&[
            (main, ROOT.into()),
            (committed, COMMITS.into()),
            (parent, CHILDREN.into()),
            (ruled, LOCK_RULES.into()),
            (locked, LOCKS.into()),
            (current, WORKSPACE),
        ]));
        assert!(!found.contains_key(&child) && !found.contains_key(&free) && !found.contains_key(&deleted));
        Ok(())
    }
}

/// What each reason says: the message the server's refusal and the client's errors carry, and the GUI shows.
mod messages {
    use super::*;

    #[rstest]
    #[case::root(ROOT, "The root branch can't be deleted")]
    #[case::commits(COMMITS, "This branch has commits and cannot be deleted")]
    #[case::children(CHILDREN, "This branch has child branches and cannot be deleted")]
    #[case::lock_rules(LOCK_RULES, "Lock rules apply to this branch, so it must be removed from them before it can be deleted")]
    #[case::locks(LOCKS, "Files are locked on or toward this branch, so their locks must be removed before it can be deleted")]
    fn a_branchs_own_reason(#[case] blocker: BranchDeleteBlocker, #[case] expected: &str) {
        assert_eq!(blocker.to_string(), expected);
        // The client passes the branch's own reasons on as they are.
        assert_eq!(WorkspaceBranchDeleteBlocker::from(blocker).to_string(), expected);
    }

    #[test]
    fn the_workspace_is_on_it() {
        assert_eq!(WORKSPACE.to_string(), "The workspace is on this branch, so switch to another branch before deleting it");
    }

    /// The server's refusal is an error made from the reason, so it carries the same message.
    #[test]
    fn as_an_error() {
        assert_eq!(anyhow::Error::from(LOCKS).to_string(), LOCKS.to_string());
        assert_eq!(anyhow::Error::from(WORKSPACE).to_string(), WORKSPACE.to_string());
    }
}
