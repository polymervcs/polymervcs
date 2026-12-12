//! `move_working_parent`, which rewrites the workspace's files from one commit's tree to another's.

use super::*;
use crate::{
    open_db,
    testing::{TestWorkspace, Tree},
    workspace::op::pending::refresh_pending,
};

#[tokio::test]
async fn moving_sets_when_the_files_matched() -> Result<(), anyhow::Error> {
    let tree1 = Tree::new().file("a.txt", "a").file("b.txt", "b");
    let tree2 = Tree::new().file("a.txt", "changed").file("c.txt", "c");
    let mut ws = TestWorkspace::with_tree(&tree1).await?;
    let from = ws.workspace().await?.working_parent;
    let c2 = ws.repo.commit(ws.repo.main, &tree2).await?;

    let before = jiff::Timestamp::now();
    move_working_parent(&mut open_db(&ws.dir).await?, &mut open_workspace_db(&ws.dir).await?, &from, Parent::Commit(c2), &ws.dir).await?;
    let after = jiff::Timestamp::now();

    assert_eq!(ws.disk_tree()?, tree2);
    let workspace = ws.workspace().await?;
    assert_eq!(workspace.working_parent, Parent::Commit(c2));
    assert!(before <= workspace.files_matched_at && workspace.files_matched_at <= after, "{before} <= {} <= {after}", workspace.files_matched_at);

    Ok(())
}

// Where file systems ignore case, a folder renamed only by case and holding an ignored file stays for it, and writing
// the folder found it already there under its old name, which it kept: `refresh_pending` then found the rename undone
#[rustfmt::skip]
#[rstest::rstest]
#[case::a_file("a.txt", "A.txt", &[])]
#[case::a_folder("Dir", "dir", &[])]
#[case::a_folder_with_an_ignored_file("Dir", "dir", &[("Dir/debug.log", "dir/debug.log")])]
#[case::a_folder_with_an_ignored_file_to_upper_case("low", "LOW", &[("low/debug.log", "LOW/debug.log")])]
#[tokio::test]
async fn a_rename_only_by_case_gives_the_new_name(#[case] from: &str, #[case] to: &str, #[case] ignored: &[(&str, &str)]) -> Result<(), anyhow::Error> {
    let tree = |name: &str| match name.contains('.') {
        true => Tree::new().file(".pvcsignore", "*.log\n").file(name, "contents"),
        false => Tree::new().file(".pvcsignore", "*.log\n").file(&format!("{name}/x.txt"), "x"),
    };
    let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree(from)).await? else { return Ok(()); };
    for (before, _) in ignored {
        ws.write(before, "log")?;
    }
    let from_parent = ws.workspace().await?.working_parent;
    let c2 = ws.repo.commit(ws.repo.main, &tree(to)).await?;

    let folders = move_working_parent(&mut open_db(&ws.dir).await?, &mut open_workspace_db(&ws.dir).await?, &from_parent, Parent::Commit(c2), &ws.dir).await?;
    refresh_ignored_folders(&ws.dir, folders).await?;

    let expected = ignored.iter().fold(tree(to), |tree, (_, after)| tree.file(after, "log"));
    assert_eq!(ws.disk_tree()?, expected);
    refresh_pending(&ws.dir).await?;
    assert!(ws.pending().await?.is_empty());
    Ok(())
}
