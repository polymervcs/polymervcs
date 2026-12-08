//! `get_working_parent_branch_and_commit`: from what a workspace works from (a branch with no commits yet, or a
//! commit), the branch it's on, that branch's full name, and the commit. The GUI, `status`, diffs and merges read the
//! workspace's branch through it.

use common::{
    db::{
        branch::BranchId,
        commit::CommitId,
        onetomany::{branchcommits::BranchCommits, branchparents::Parent},
    },
    get_working_parent_branch_and_commit,
    testing::{TestRepo, Tree},
};
use uuid::Uuid;

fn tree() -> Tree {
    Tree::new().file("a.txt", "a")
}

/// The branch's ID and full name, and the commit's ID, from what `get_working_parent_branch_and_commit` returns.
async fn ids(repo: &mut TestRepo, working_parent: Parent) -> Result<(BranchId, String, Option<CommitId>), anyhow::Error> {
    let ((branch, full_name), commit) = get_working_parent_branch_and_commit(&mut repo.db, &working_parent).await?;
    Ok((branch.branch_id, full_name, commit.map(|commit| commit.commit_id)))
}

#[tokio::test]
async fn the_root_branch_before_its_first_commit() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;

    let ((branch, full_name), commit) = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Branch(main)).await?;

    assert_eq!(branch.branch_id, main);
    assert_eq!(branch.name, "main");
    assert_eq!(full_name, "main");
    assert_eq!(commit, None);
    Ok(())
}

/// Working from a branch is only for one with no commits, but nothing checks: it's the branch, with no commit, even
/// when it has some.
#[tokio::test]
async fn a_branch_with_commits() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    repo.commit(main, &tree()).await?;

    assert_eq!(ids(&mut repo, Parent::Branch(main)).await?, (main, "main".to_string(), None));
    Ok(())
}

#[tokio::test]
async fn a_branch_made_from_a_branch_has_its_full_name() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let feature = repo.branch("feature", Parent::Branch(main)).await?;
    let fix = repo.branch("fix", Parent::Branch(feature)).await?;

    let ((branch, full_name), commit) = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Branch(fix)).await?;

    assert_eq!(branch.branch_id, fix);
    assert_eq!(branch.name, "fix");
    assert_eq!(full_name, "main/feature/fix");
    assert_eq!(commit, None);
    Ok(())
}

#[tokio::test]
async fn a_commit_on_the_root_branch() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let c1 = repo.commit(main, &tree()).await?;
    let c2 = repo.commit(main, &tree().file("b.txt", "b")).await?;

    let ((branch, full_name), commit) = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Commit(c2)).await?;

    assert_eq!(branch.branch_id, main);
    assert_eq!(full_name, "main");
    let commit = commit.expect("working from a commit gives the commit");
    assert_eq!(commit.commit_id, c2);
    assert_eq!(commit.parent_commit_id, Some(c1));
    assert_eq!(commit.root_file_id, repo.root_file_id(c2).await?);
    Ok(())
}

/// Not only the latest: a workspace can be moved back to an earlier commit.
#[tokio::test]
async fn an_earlier_commit() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let c1 = repo.commit(main, &tree()).await?;
    repo.commit(main, &tree().file("b.txt", "b")).await?;

    assert_eq!(ids(&mut repo, Parent::Commit(c1)).await?, (main, "main".to_string(), Some(c1)));
    Ok(())
}

/// The commit is on the branch made from main's commit, not on main, and the branch's full name goes through main.
#[tokio::test]
async fn a_commit_on_a_branch_made_from_a_commit() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let c1 = repo.commit(main, &tree()).await?;
    let feature = repo.branch("feature", Parent::Commit(c1)).await?;
    let c2 = repo.commit(feature, &tree().file("b.txt", "b")).await?;
    let fix = repo.branch("fix", Parent::Branch(feature)).await?;
    let c3 = repo.commit(fix, &tree().file("c.txt", "c")).await?;

    assert_eq!(ids(&mut repo, Parent::Commit(c1)).await?, (main, "main".to_string(), Some(c1)));
    assert_eq!(ids(&mut repo, Parent::Commit(c2)).await?, (feature, "main/feature".to_string(), Some(c2)));
    assert_eq!(ids(&mut repo, Parent::Commit(c3)).await?, (fix, "main/feature/fix".to_string(), Some(c3)));
    assert_eq!(ids(&mut repo, Parent::Branch(fix)).await?, (fix, "main/feature/fix".to_string(), None));
    Ok(())
}

#[tokio::test]
async fn a_missing_branch_is_an_error() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let missing = BranchId(Uuid::from_u128(1));

    let err = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Branch(missing)).await.unwrap_err();

    assert_eq!(err.to_string(), format!("Branch {missing:?} not found"));
    Ok(())
}

/// What a workspace sees after someone else deletes the branch it's on and it syncs.
#[tokio::test]
async fn a_deleted_branch_is_an_error() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let feature = repo.branch("feature", Parent::Branch(main)).await?;
    repo.delete_branch(feature).await?;

    let err = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Branch(feature)).await.unwrap_err();

    assert_eq!(err.to_string(), format!("Branch {feature:?} not found"));
    Ok(())
}

#[tokio::test]
async fn a_missing_commit_is_an_error() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    repo.commit(main, &tree()).await?;

    let err = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Commit(CommitId(99))).await.unwrap_err();

    assert_eq!(err.to_string(), "Commit CommitId(99) not found");
    Ok(())
}

/// What a workspace sees after someone else deletes the commit it's on and it syncs.
#[tokio::test]
async fn a_deleted_commit_is_an_error() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    repo.commit(main, &tree()).await?;
    let c2 = repo.commit(main, &tree().file("b.txt", "b")).await?;
    repo.delete_commit(c2).await?;

    let err = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Commit(c2)).await.unwrap_err();

    assert_eq!(err.to_string(), format!("Commit {c2:?} not found"));
    Ok(())
}

/// A commit with no `BranchCommits` row, which neither the server nor a sync leaves. `CommitId::get_branch` reports it
/// as an error of its own rather than returning `None`, so the "Branch for commit ... not found" error is never given.
#[tokio::test]
async fn a_commit_on_no_branch_is_an_error() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let c1 = repo.commit(main, &tree()).await?;
    BranchCommits::filter_by_commit_id(c1).delete().exec(&mut repo.db).await?;

    let err = get_working_parent_branch_and_commit(&mut repo.db, &Parent::Commit(c1)).await.unwrap_err();

    assert_eq!(err.to_string(), format!("BranchCommits with \"commit_id\" {c1} does not exist"));
    Ok(())
}
