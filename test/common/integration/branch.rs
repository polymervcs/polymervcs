//! Branch queries (`db/branch.rs`): full names (`main/feature/fix`) and finding a branch from one, a branch's parent and
//! children, its latest commit, the commit it was made from, and where a workspace switching to it works from.
//!
//! A branch is made from a branch (before that branch has commits, or after) or from a commit, and its full name goes
//! through whatever it was made from, so `main/feature` can be a branch made from `main` or from one of its commits.

use common::{
    db::{
        branch::{Branch, BranchId},
        commit::CommitId,
        onetomany::branchparents::Parent,
    },
    testing::{TestRepo, Tree},
};
use uuid::Uuid;

fn tree(contents: &str) -> Tree {
    Tree::new().file("a.txt", contents)
}

async fn row(repo: &mut TestRepo, branch_id: BranchId) -> Result<Branch, anyhow::Error> {
    Branch::filter_by_branch_id(branch_id).first().exec(&mut repo.db).await?
        .ok_or_else(|| anyhow::anyhow!("Branch {branch_id} not in the database"))
}

async fn full_name(repo: &mut TestRepo, branch_id: BranchId) -> Result<String, anyhow::Error> {
    branch_id.get_full_branch_name(&mut repo.db).await
}

/// The ID of the branch `get_from_full_branch_name` finds.
async fn find(repo: &mut TestRepo, full_branch_name: &str) -> Result<Option<BranchId>, anyhow::Error> {
    Ok(Branch::get_from_full_branch_name(&mut repo.db, full_branch_name).await?.map(|branch| branch.branch_id))
}

/// The ID of the child named `name` that `get_child` finds under `parent`.
async fn child(repo: &mut TestRepo, parent: BranchId, name: &str) -> Result<Option<BranchId>, anyhow::Error> {
    let parent = row(repo, parent).await?;
    Ok(Branch::get_child(&mut repo.db, &parent, name).await?.map(|branch| branch.branch_id))
}

async fn parent(repo: &mut TestRepo, branch_id: BranchId) -> Result<Option<BranchId>, anyhow::Error> {
    let branch = row(repo, branch_id).await?;
    Ok(Branch::get_parent(&mut repo.db, &branch).await?.map(|branch| branch.branch_id))
}

async fn from_parent(repo: &mut TestRepo, parent: Parent) -> Result<Option<BranchId>, anyhow::Error> {
    Ok(Branch::get_from_parent(&mut repo.db, &parent).await?.map(|branch| branch.branch_id))
}

async fn latest_commit(repo: &mut TestRepo, branch_id: BranchId) -> Result<Option<CommitId>, anyhow::Error> {
    Ok(branch_id.get_latest_commit(&mut repo.db).await?.map(|commit| commit.commit_id))
}

async fn parent_commit(repo: &mut TestRepo, branch_id: BranchId) -> Result<Option<CommitId>, anyhow::Error> {
    Ok(branch_id.get_parent_commit(&mut repo.db).await?.map(|commit| commit.commit_id))
}

mod full_branch_name {
    use super::*;

    #[tokio::test]
    async fn the_root_branch_is_its_name() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        assert_eq!(full_name(&mut repo, main).await?, "main");
        Ok(())
    }

    #[tokio::test]
    async fn a_branch_made_from_a_branch_goes_through_it() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;

        assert_eq!(full_name(&mut repo, feature).await?, "main/feature");
        assert_eq!(full_name(&mut repo, fix).await?, "main/feature/fix");
        Ok(())
    }

    /// Made from an earlier commit, not the latest, to show it's the commit's branch that counts.
    #[tokio::test]
    async fn a_branch_made_from_a_commit_goes_through_the_commits_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        repo.commit(main, &tree("2")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;

        assert_eq!(full_name(&mut repo, feature).await?, "main/feature");
        Ok(())
    }

    /// Branches made from commits and from branches, mixed: `fix` from a commit on `feature`, which was made from
    /// `main` before `main` had commits, and `docs` from `fix` itself.
    #[tokio::test]
    async fn a_chain_of_branches_made_from_commits_and_branches() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let c1 = repo.commit(feature, &tree("1")).await?;
        let fix = repo.branch("fix", Parent::Commit(c1)).await?;
        repo.commit(fix, &tree("2")).await?;
        let docs = repo.branch("docs", Parent::Branch(fix)).await?;

        assert_eq!(full_name(&mut repo, fix).await?, "main/feature/fix");
        assert_eq!(full_name(&mut repo, docs).await?, "main/feature/fix/docs");
        Ok(())
    }

    /// Full names are worked out each time, so renaming a branch renames every branch under it.
    #[tokio::test]
    async fn renaming_a_branch_changes_the_full_names_under_it() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let c1 = repo.commit(feature, &tree("1")).await?;
        let fix = repo.branch("fix", Parent::Commit(c1)).await?;

        Branch::update_by_branch_id(feature).name("renamed").exec(&mut repo.db).await?;

        assert_eq!(full_name(&mut repo, fix).await?, "main/renamed/fix");
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_branch_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;

        let err = full_name(&mut repo, BranchId(Uuid::from_u128(1))).await.unwrap_err();

        assert_eq!(err.to_string(), "Branch doesn't exist");
        Ok(())
    }

    #[tokio::test]
    async fn a_deleted_branch_is_an_error() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.delete_branch(feature).await?;

        let err = full_name(&mut repo, feature).await.unwrap_err();

        assert_eq!(err.to_string(), "Branch doesn't exist");
        Ok(())
    }
}

mod from_full_branch_name {
    use super::*;

    #[tokio::test]
    async fn finds_the_root_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        assert_eq!(find(&mut repo, "main").await?, Some(main));
        Ok(())
    }

    /// Two `fix` branches, one under a branch made from `main` and one under a branch made from a commit on `main`:
    /// each full name finds its own, and the leaf name alone or under the wrong parent finds neither.
    #[tokio::test]
    async fn branches_with_the_same_name_under_different_parents() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let ui = repo.branch("ui", Parent::Branch(main)).await?;
        let ui_fix = repo.branch("fix", Parent::Branch(ui)).await?;
        let c1 = repo.commit(main, &tree("1")).await?;
        let api = repo.branch("api", Parent::Commit(c1)).await?;
        let c2 = repo.commit(api, &tree("2")).await?;
        let api_fix = repo.branch("fix", Parent::Commit(c2)).await?;

        assert_eq!(find(&mut repo, "main/ui/fix").await?, Some(ui_fix));
        assert_eq!(find(&mut repo, "main/api/fix").await?, Some(api_fix));
        assert_eq!(find(&mut repo, "fix").await?, None);
        assert_eq!(find(&mut repo, "main/fix").await?, None);
        assert_eq!(find(&mut repo, "main/other/fix").await?, None);
        Ok(())
    }

    #[rstest::rstest]
    #[case::unknown("nope")]
    #[case::unknown_under_main("main/nope")]
    #[case::empty("")]
    #[case::ends_in_a_slash("main/")]
    #[case::starts_with_a_slash("/main")]
    #[case::the_middle_only("feature")]
    #[case::a_missing_parent("feature/fix")]
    #[case::other_case("Main")]
    #[case::other_case_lower_down("main/Feature")]
    #[tokio::test]
    async fn names_that_find_nothing(#[case] full_branch_name: &str) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.branch("fix", Parent::Branch(feature)).await?;

        assert_eq!(find(&mut repo, full_branch_name).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn not_a_deleted_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.delete_branch(feature).await?;

        assert_eq!(find(&mut repo, "main/feature").await?, None);
        Ok(())
    }
}

mod child {
    use super::*;

    /// Made before `main` has commits, so its commit list is empty (an empty `IN` list).
    #[tokio::test]
    async fn a_child_made_from_the_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(child(&mut repo, main, "feature").await?, Some(feature));
        Ok(())
    }

    #[tokio::test]
    async fn a_child_made_from_the_branch_after_it_has_commits() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(child(&mut repo, main, "feature").await?, Some(feature));
        Ok(())
    }

    #[tokio::test]
    async fn children_made_from_its_commits() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        let old = repo.branch("old", Parent::Commit(c1)).await?;
        let new = repo.branch("new", Parent::Commit(c2)).await?;

        assert_eq!(child(&mut repo, main, "old").await?, Some(old));
        assert_eq!(child(&mut repo, main, "new").await?, Some(new));
        Ok(())
    }

    /// Past the size the database's `IN` lists are split at elsewhere, with the child made from the first commit.
    #[tokio::test]
    async fn a_child_made_from_one_of_many_commits() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("0")).await?;
        for i in 1..150 {
            repo.commit(main, &tree(&i.to_string())).await?;
        }
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;

        assert_eq!(child(&mut repo, main, "feature").await?, Some(feature));
        Ok(())
    }

    #[tokio::test]
    async fn not_a_grandchild() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let c1 = repo.commit(feature, &tree("1")).await?;
        repo.branch("fix", Parent::Commit(c1)).await?;
        repo.branch("docs", Parent::Branch(feature)).await?;

        assert_eq!(child(&mut repo, main, "fix").await?, None);
        assert_eq!(child(&mut repo, main, "docs").await?, None);
        Ok(())
    }

    /// `ui/fix` and `api/fix`: each parent finds only its own.
    #[tokio::test]
    async fn not_another_branchs_child_of_the_same_name() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let ui = repo.branch("ui", Parent::Branch(main)).await?;
        let api = repo.branch("api", Parent::Branch(main)).await?;
        let c1 = repo.commit(api, &tree("1")).await?;
        let ui_fix = repo.branch("fix", Parent::Branch(ui)).await?;
        let api_fix = repo.branch("fix", Parent::Commit(c1)).await?;

        assert_eq!(child(&mut repo, ui, "fix").await?, Some(ui_fix));
        assert_eq!(child(&mut repo, api, "fix").await?, Some(api_fix));
        assert_eq!(child(&mut repo, main, "fix").await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn not_a_child_of_another_name() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(child(&mut repo, main, "other").await?, None);
        assert_eq!(child(&mut repo, main, "Feature").await?, None);
        assert_eq!(child(&mut repo, main, "main").await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn not_a_deleted_child() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.delete_branch(feature).await?;

        assert_eq!(child(&mut repo, main, "feature").await?, None);
        Ok(())
    }
}

mod parent {
    use super::*;

    #[tokio::test]
    async fn the_root_branch_has_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;

        assert_eq!(parent(&mut repo, main).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn the_branch_it_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;

        assert_eq!(parent(&mut repo, feature).await?, Some(main));
        assert_eq!(parent(&mut repo, fix).await?, Some(feature));
        Ok(())
    }

    /// The branch the commit is on, not where that branch came from.
    #[tokio::test]
    async fn the_branch_of_the_commit_it_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let c1 = repo.commit(feature, &tree("1")).await?;
        let fix = repo.branch("fix", Parent::Commit(c1)).await?;

        assert_eq!(parent(&mut repo, fix).await?, Some(feature));
        Ok(())
    }
}

mod from_parent {
    use super::*;

    #[tokio::test]
    async fn a_branch_is_itself() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;

        assert_eq!(from_parent(&mut repo, Parent::Branch(main)).await?, Some(main));
        assert_eq!(from_parent(&mut repo, Parent::Branch(feature)).await?, Some(feature));
        Ok(())
    }

    #[tokio::test]
    async fn a_commit_is_its_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let c2 = repo.commit(feature, &tree("2")).await?;

        assert_eq!(from_parent(&mut repo, Parent::Commit(c1)).await?, Some(main));
        assert_eq!(from_parent(&mut repo, Parent::Commit(c2)).await?, Some(feature));
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_or_deleted_branch_is_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        repo.delete_branch(feature).await?;

        assert_eq!(from_parent(&mut repo, Parent::Branch(BranchId(Uuid::from_u128(1)))).await?, None);
        assert_eq!(from_parent(&mut repo, Parent::Branch(feature)).await?, None);
        Ok(())
    }

    /// What the server sees when a workspace commits, branches or locks from a commit someone else deleted, and what a
    /// workspace sees when the commit it's merging from is deleted. The callers all report a missing branch their own
    /// way (the server as "The commit's parent no longer exists" and so on), which a missing commit used to skip by
    /// being an error with the database's message instead.
    #[tokio::test]
    async fn a_missing_or_deleted_commit_is_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.delete_commit(c2).await?;

        assert_eq!(from_parent(&mut repo, Parent::Commit(CommitId(99))).await?, None);
        assert_eq!(from_parent(&mut repo, Parent::Commit(c2)).await?, None);
        assert_eq!(Branch::get_from_commit_id(&mut repo.db, &c2).await?, None);
        Ok(())
    }
}

mod latest_commit {
    use super::*;

    #[tokio::test]
    async fn none_before_the_first_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        assert_eq!(latest_commit(&mut repo, main).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn the_last_of_a_line_of_commits() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        assert_eq!(latest_commit(&mut repo, main).await?, Some(c1));

        repo.commit(main, &tree("2")).await?;
        let c3 = repo.commit(main, &tree("3")).await?;
        assert_eq!(latest_commit(&mut repo, main).await?, Some(c3));
        Ok(())
    }

    #[tokio::test]
    async fn the_one_before_once_the_latest_is_deleted() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;
        repo.delete_commit(c2).await?;

        assert_eq!(latest_commit(&mut repo, main).await?, Some(c1));
        Ok(())
    }

    /// A branch made from a commit has none of its own until it's committed to, and commits on it don't count for the
    /// branch it was made from, though the first one's parent is on that branch.
    #[tokio::test]
    async fn only_commits_on_the_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        assert_eq!(latest_commit(&mut repo, feature).await?, None);

        repo.commit(feature, &tree("2")).await?;
        let c3 = repo.commit(feature, &tree("3")).await?;
        assert_eq!(latest_commit(&mut repo, feature).await?, Some(c3));
        assert_eq!(latest_commit(&mut repo, main).await?, Some(c1));

        let c4 = repo.commit(main, &tree("4")).await?;
        assert_eq!(latest_commit(&mut repo, main).await?, Some(c4));
        assert_eq!(latest_commit(&mut repo, feature).await?, Some(c3));
        Ok(())
    }

    #[tokio::test]
    async fn merges_in_either_direction() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let c2 = repo.commit(feature, &tree("2")).await?;
        let c3 = repo.merge_commit(main, c2, &tree("2")).await?;
        let c4 = repo.merge_commit(feature, c3, &tree("2")).await?;

        assert_eq!(latest_commit(&mut repo, main).await?, Some(c3));
        assert_eq!(latest_commit(&mut repo, feature).await?, Some(c4));
        Ok(())
    }
}

mod parent_commit {
    use super::*;

    #[tokio::test]
    async fn the_root_branch_has_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        assert_eq!(parent_commit(&mut repo, main).await?, None);

        repo.commit(main, &tree("1")).await?;
        assert_eq!(parent_commit(&mut repo, main).await?, None);
        Ok(())
    }

    /// The commit it was made from, not the branch's latest, which may come later.
    #[tokio::test]
    async fn the_commit_it_was_made_from() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        repo.commit(main, &tree("2")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.commit(feature, &tree("3")).await?;

        assert_eq!(parent_commit(&mut repo, feature).await?, Some(c1));
        Ok(())
    }

    #[tokio::test]
    async fn up_through_branches_made_from_branches() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;
        let docs = repo.branch("docs", Parent::Branch(fix)).await?;

        assert_eq!(parent_commit(&mut repo, docs).await?, Some(c1));
        Ok(())
    }

    /// Up to the root without passing a commit.
    #[tokio::test]
    async fn none_from_branches_made_from_branches_up_to_the_root() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let feature = repo.branch("feature", Parent::Branch(main)).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;

        assert_eq!(parent_commit(&mut repo, fix).await?, None);
        Ok(())
    }

    /// A branch made from a branch starts where that branch starts, not from its latest commit, even if it has commits
    /// by then.
    #[tokio::test]
    async fn a_branch_made_from_a_branch_with_commits_starts_where_that_branch_starts() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        repo.commit(feature, &tree("2")).await?;
        let fix = repo.branch("fix", Parent::Branch(feature)).await?;
        repo.commit(main, &tree("3")).await?;
        let from_main = repo.branch("from-main", Parent::Branch(main)).await?;

        assert_eq!(parent_commit(&mut repo, fix).await?, Some(c1));
        assert_eq!(parent_commit(&mut repo, from_main).await?, None);
        Ok(())
    }

    /// Nothing checks that the branch exists: one with no parent row has no parent commit.
    #[tokio::test]
    async fn a_missing_branch_has_none() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;

        assert_eq!(parent_commit(&mut repo, BranchId(Uuid::from_u128(1))).await?, None);
        Ok(())
    }
}

mod latest_working_parent {
    use super::*;

    async fn latest_working_parent(repo: &mut TestRepo, branch_id: BranchId) -> Result<Parent, anyhow::Error> {
        Branch::get_latest_working_parent(&mut repo.db, &branch_id).await
    }

    #[tokio::test]
    async fn the_branch_before_its_first_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;

        assert_eq!(latest_working_parent(&mut repo, main).await?, Parent::Branch(main));
        Ok(())
    }

    #[tokio::test]
    async fn its_latest_commit() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.commit(main, &tree("1")).await?;
        let c2 = repo.commit(main, &tree("2")).await?;

        assert_eq!(latest_working_parent(&mut repo, main).await?, Parent::Commit(c2));
        Ok(())
    }

    /// The branch, not the commit it was made from: a commit from the branch goes on it.
    #[tokio::test]
    async fn a_branch_made_from_a_commit_with_none_of_its_own() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let c1 = repo.commit(main, &tree("1")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;

        assert_eq!(latest_working_parent(&mut repo, feature).await?, Parent::Branch(feature));
        Ok(())
    }

    /// Nothing checks that the branch exists, which `switch` does first.
    #[tokio::test]
    async fn a_missing_branch_is_itself() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let missing = BranchId(Uuid::from_u128(1));

        assert_eq!(latest_working_parent(&mut repo, missing).await?, Parent::Branch(missing));
        Ok(())
    }
}

/// `Branch::validate_name`, which the server checks a new or renamed branch's name with.
mod validate_name {
    use super::*;

    const EMPTY: &str = "Enter a branch name";
    const SLASH: &str = "Branch names can't contain /, which separates the names in a full name like main/feature";

    /// A `/` would make a full name read as more branches than it has.
    #[rstest::rstest]
    #[case::empty("", EMPTY)]
    #[case::only_a_slash("/", SLASH)]
    #[case::a_slash_inside("a/b", SLASH)]
    #[case::a_slash_after("a/", SLASH)]
    #[case::a_slash_before("/a", SLASH)]
    #[case::a_full_name("main/feature", SLASH)]
    #[case::two_slashes("a//b", SLASH)]
    fn refuses_an_empty_name_or_one_with_a_slash(#[case] name: &str, #[case] reason: &str) {
        assert_eq!(Branch::validate_name(name), Err(reason));
    }

    #[rstest::rstest]
    #[case::plain("feature")]
    #[case::the_roots_name("main")]
    #[case::one_character("a")]
    #[case::spaces("with space")]
    #[case::only_a_space(" ")]
    #[case::dots("v1.2")]
    #[case::a_backslash("a\\b")]
    #[case::non_ascii("ünïcode")]
    #[case::other_punctuation("fix-#12_(again)!")]
    fn takes_any_other_name(#[case] name: &str) {
        assert_eq!(Branch::validate_name(name), Ok(()));
    }
}
