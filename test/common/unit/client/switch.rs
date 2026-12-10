//! `move_working_parent`, which rewrites the workspace's files from one commit's tree to another's.

use super::*;
use crate::{
    open_db,
    testing::{TestWorkspace, Tree},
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
