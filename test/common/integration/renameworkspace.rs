//! Renaming a workspace (`rename_workspace`): only its name changes, not its ID, its folder or its pending changes.

use common::{
    testing::{TestWorkspace, Tree},
    workspace::{op::{pending::refresh_pending, renameworkspace::rename_workspace}, workspace::Workspace},
};
use rstest::rstest;

#[rstest]
#[case::another_name("Laptop", "Laptop")]
#[case::spaces_around_it_are_dropped("  My laptop ", "My laptop")]
#[case::a_name_no_folder_can_have("art/2026: \u{e9}", "art/2026: \u{e9}")]
#[tokio::test]
async fn only_the_name_changes(#[case] name: &str, #[case] expected: &str) -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
    ws.write("a.txt", "changed")?;
    refresh_pending(&ws.dir).await?;
    let before = ws.workspace().await?;
    let pending = ws.pending().await?;

    rename_workspace(&ws.dir, name).await?;

    assert_eq!(ws.workspace().await?, Workspace { name: expected.to_owned(), ..before });
    assert_eq!(ws.pending().await?, pending);
    assert!(ws.dir.is_dir());
    Ok(())
}

#[rstest]
#[case::empty("")]
#[case::only_spaces("  ")]
#[tokio::test]
async fn an_empty_name_is_refused(#[case] name: &str) -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::new().await?;
    let before = ws.workspace().await?;

    let err = rename_workspace(&ws.dir, name).await.expect_err("Renamed to nothing");

    assert_eq!(err.to_string(), "Enter a workspace name");
    assert_eq!(ws.workspace().await?, before);
    Ok(())
}
