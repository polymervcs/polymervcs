//! `merge_from_branch` and `merge_from_commit`, which start a merge only with nothing pending in the workspace. The
//! check comes before the server is asked, so these need no server; a `TestHome` keeps them off the real config and
//! keyring in case they go further.

use common::{
    client::merge::{merge_from_branch, merge_from_commit},
    db::{commit::CommitId, onetomany::branchparents::Parent},
    testing::{TestHome, TestWorkspace, Tree, rp},
    workspace::op::pending::{refresh_pending, update_pending_file_to_be_committed},
};

const PENDING: &str = "Cannot start a merge while the workspace has pending changes";

fn tree() -> Tree {
    Tree::new().file("a.txt", "a").file("b/c.txt", "c")
}

/// A workspace on `main` with something to merge from: a commit on a branch named `incoming`, made from the
/// workspace's commit.
async fn with_incoming() -> Result<(TestWorkspace, CommitId), anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(&tree()).await?;
    let commit = ws.working_commit().await?.expect("No commit");
    let incoming = ws.repo.branch("incoming", Parent::Commit(commit)).await?;
    let from = ws.repo.commit(incoming, &tree().file("n.txt", "n")).await?;
    Ok((ws, from))
}

#[tokio::test]
async fn from_a_commit_is_refused_with_a_pending_change() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let (ws, from) = with_incoming().await?;
    ws.write("a.txt", "local")?;
    refresh_pending(&ws.dir).await?;
    let err = merge_from_commit(&from, &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), PENDING);
    assert_eq!(ws.active_merge().await?, None);
    assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
    Ok(())
}

#[tokio::test]
async fn from_a_branch_is_refused_with_a_pending_change() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let (ws, _) = with_incoming().await?;
    ws.write("new.txt", "new")?;
    refresh_pending(&ws.dir).await?;
    let err = merge_from_branch(&"incoming".to_string(), &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), PENDING);
    assert_eq!(ws.active_merge().await?, None);
    Ok(())
}

#[tokio::test]
async fn a_change_not_to_be_committed_counts_too() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let (ws, from) = with_incoming().await?;
    ws.write("a.txt", "local")?;
    refresh_pending(&ws.dir).await?;
    update_pending_file_to_be_committed(&ws.dir, false, rp("a.txt")).await?;
    let err = merge_from_commit(&from, &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), PENDING);
    Ok(())
}

#[tokio::test]
async fn with_nothing_pending_it_goes_on_to_the_server() -> Result<(), anyhow::Error> {
    // Not signed in to the (missing) server, so it stops there, past the check
    let _home = TestHome::install()?;
    let (ws, from) = with_incoming().await?;
    let err = merge_from_commit(&from, &ws.dir).await.expect_err("The merge was started without a server");
    assert_ne!(err.to_string(), PENDING);
    assert_eq!(ws.active_merge().await?, None);
    Ok(())
}
