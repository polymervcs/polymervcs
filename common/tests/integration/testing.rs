//! Checks that integration tests can reach `common::testing`.

use common::testing::{self, TestRepo, Tree};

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
