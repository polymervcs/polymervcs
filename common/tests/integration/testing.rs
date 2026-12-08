//! Checks that integration tests can reach `common::testing` and its fixtures.

use common::{testing::{self, TestRepo, TestWorkspace, Tree}, workspace::op::pending::refresh_pending};

#[test]
fn integration_tests_can_use_the_testing_module() {
    assert_eq!(testing::sorted(["b", "a"]), vec!["a", "b"]);
}

#[tokio::test]
async fn integration_tests_can_use_test_repo() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let tree = Tree::new().file("a/b.txt", "b");
    let commit_id = repo.commit(repo.main, &tree).await?;
    assert_eq!(repo.tree(commit_id).await?, tree);
    Ok(())
}

#[tokio::test]
async fn integration_tests_can_use_test_workspace() -> Result<(), anyhow::Error> {
    let tree = Tree::new().file("a/b.txt", "b").dir("empty");
    let ws = TestWorkspace::with_tree(&tree).await?;
    refresh_pending(&ws.dir).await?;
    assert!(ws.pending().await?.is_empty());
    assert_eq!(ws.disk_tree()?, tree);
    Ok(())
}
