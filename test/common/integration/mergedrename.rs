//! `rename_file` of paths a merge touches: what it wrote or deleted, a folder holding what it wrote, and a name in a
//! folder it deleted. A pending rename names a committed file, which a merged path isn't, so each of these is recorded
//! as a delete and an add, as `refresh_pending` records it.
//!
//! Each test checks the result with the oracle, which folds the merged files into the pending rows as a commit does,
//! and that `refresh_pending` then changes nothing.
//!
//! Each merge starts from `TestWorkspace::merging`, which skips the server, with every blob already cached.

use rstest::rstest;

use common::{
    client::merge::{apply_merge, resolve_conflicts},
    db::op::merge::ConflictResolution,
    testing::{TestWorkspace, Tree, rp},
    workspace::op::{addfile::add_file, changefile::change_file, pending::refresh_pending, renamefile::rename_file},
};

/// Files and folders at three depths, and a folder and a file the merge leaves alone.
fn base_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .file("b/k.txt", "k")
        .file("f.txt", "f")
        .file("g/h.txt", "h")
}

/// The workspace's commit: the base tree and a file only it added, which the merge doesn't list.
fn workspace_tree() -> Tree {
    base_tree().file("w.txt", "w")
}

/// The incoming commit: adds a file and a folder with a file and an empty folder in it, changes a file, and deletes a
/// file and a folder.
fn incoming_tree() -> Tree {
    base_tree()
        .file("n.txt", "n")
        .file("new/x.txt", "x")
        .dir("new/empty")
        .file("b/c.txt", "incoming")
        .without("f.txt")
        .without("b/d")
}

/// What `incoming_tree` merges once applied.
const MERGED: [&str; 8] = ["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"];

/// A workspace with `incoming`'s merge applied, and nothing pending.
async fn applied_from(incoming: &Tree) -> Result<TestWorkspace, anyhow::Error> {
    let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), incoming).await?;
    apply_merge(&ws.dir).await?;
    assert!(ws.pending().await?.is_empty());
    Ok(ws)
}

/// A workspace with the incoming tree's merge applied, and nothing pending.
async fn applied() -> Result<TestWorkspace, anyhow::Error> {
    let ws = applied_from(&incoming_tree()).await?;
    assert_eq!(ws.merged().await?, MERGED);
    Ok(ws)
}

/// Renames on disk, then tells `rename_file`, as the watcher does.
async fn rename(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &rp(from), rp(to)).await
}

/// Writes a file in a new folder and tells `add_file` of the folder, as the watcher does.
async fn add_in_new_folder(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    ws.write(path, "local")?;
    let folder = path.rsplit_once('/').expect("a path in a folder").0;
    add_file(&ws.dir, &ws.path(folder), rp(folder)).await
}

/// Checks the operations gave `pending` and left the merged files as they were, that the oracle agrees, and that
/// `refresh_pending` then changes nothing.
async fn assert_recorded(ws: &mut TestWorkspace, pending: &[&str]) -> Result<(), anyhow::Error> {
    let merged = ws.merged().await?;
    assert_eq!(ws.pending().await?, pending);
    ws.check_disk().await?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
    assert_eq!(ws.merged().await?, merged, "the operations changed the merged files");
    Ok(())
}

/// The folder the merge deleted that `to` is in, which a rename there makes again first.
fn made_again(to: &str) -> Option<&str> {
    to.strip_prefix("b/d/").map(|_| "b/d")
}

/// A rename after the merge was applied, of what it wrote, of a folder holding what it wrote, or to a name it wrote
/// or deleted, gives what `refresh_pending` gives for the same rename.
#[rstest]
#[case::an_added_file("n.txt", "n2.txt", &["n.txt: Delete", "n2.txt: Add"])]
#[case::a_changed_file("b/c.txt", "b/c2.txt", &["b/c.txt: Delete", "b/c2.txt: Add"])]
#[case::a_file_in_an_added_folder("new/x.txt", "new/y.txt", &["new/x.txt: Delete", "new/y.txt: Add"])]
#[case::an_added_empty_folder("new/empty", "new/empty2", &["new/empty/: Delete", "new/empty2/: Add"])]
// Everything in it is deleted with it, what the merge wrote as much as what's committed
#[case::an_added_folder("new", "new2", &["new/: Delete", "new/empty/: Delete", "new/x.txt: Delete", "new2/: Add", "new2/empty/: Add", "new2/x.txt: Add"])]
// What the merge deleted in it is gone already, and a commit takes it as deleted with the folder
#[case::a_committed_folder_holding_merged_paths("b", "b2", &["b/: Delete", "b/c.txt: Delete", "b/k.txt: Delete", "b2/: Add", "b2/c.txt: Add", "b2/k.txt: Add"])]
#[case::an_added_file_moved_to_another_folder("n.txt", "g/n.txt", &["g/n.txt: Add", "n.txt: Delete"])]
#[case::a_committed_file_to_a_deleted_file_s_name("a.txt", "f.txt", &["a.txt: Delete", "f.txt: Add"])]
#[case::a_committed_file_to_a_deleted_folder_s_name("b/k.txt", "b/d", &["b/d: Add", "b/k.txt: Delete"])]
#[case::a_committed_folder_into_a_deleted_folder("g", "b/d/g", &["b/d/: Add", "b/d/g/: Add", "b/d/g/h.txt: Add", "g/: Delete", "g/h.txt: Delete"])]
// What it's renamed over is what the merge wrote, so it's changed from that
#[case::a_committed_file_over_an_added_one("a.txt", "n.txt", &["a.txt: Delete", "n.txt: Changed"])]
#[case::an_added_file_over_a_committed_one("n.txt", "a.txt", &["a.txt: Changed", "n.txt: Delete"])]
#[case::a_committed_file_over_a_changed_one("b/k.txt", "b/c.txt", &["b/c.txt: Changed", "b/k.txt: Delete"])]
#[tokio::test]
async fn after_applying(#[case] from: &str, #[case] to: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    if let Some(parent) = made_again(to) {
        ws.mkdir(parent)?;
        add_file(&ws.dir, &ws.path(parent), rp(parent)).await?;
    }
    rename(&ws, from, to).await?;
    assert_recorded(&mut ws, pending).await?;

    let mut refreshed = applied().await?;
    if let Some(parent) = made_again(to) { refreshed.mkdir(parent)?; }
    refreshed.rename(from, to)?;
    refresh_pending(&refreshed.dir).await?;
    assert_eq!(refreshed.pending().await?, pending, "refresh_pending records the rename differently");
    refreshed.check_disk().await
}

/// Away from what the merge touched, a rename within a folder is still one.
#[rstest]
#[case::a_file("a.txt", "a2.txt", &["a2.txt: Renamed from a.txt"])]
#[case::a_folder("g", "g2", &["g2/: Renamed from g/"])]
#[case::a_file_beside_merged_ones("b/k.txt", "b/k2.txt", &["b/k2.txt: Renamed from b/k.txt"])]
#[tokio::test]
async fn elsewhere(#[case] from: &str, #[case] to: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    rename(&ws, from, to).await?;
    assert_recorded(&mut ws, pending).await
}

/// A merged file changed since, then renamed: the change goes with the delete, and what's at the new name is new.
#[tokio::test]
async fn an_edited_merged_file() -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    ws.write("n.txt", "local")?;
    change_file(&ws.dir, &ws.path("n.txt")).await?;
    assert_recorded(&mut ws, &["n.txt: Changed"]).await?;
    rename(&ws, "n.txt", "n2.txt").await?;
    assert_recorded(&mut ws, &["n.txt: Delete", "n2.txt: Add"]).await
}

/// A committed file renamed, then renamed again to a name the merge deleted: its delete is at its committed name.
#[tokio::test]
async fn a_renamed_file_to_a_deleted_file_s_name() -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    rename(&ws, "a.txt", "a2.txt").await?;
    assert_recorded(&mut ws, &["a2.txt: Renamed from a.txt"]).await?;
    rename(&ws, "a2.txt", "f.txt").await?;
    assert_recorded(&mut ws, &["a.txt: Delete", "f.txt: Add"]).await
}

/// A merged file renamed and renamed back is changed, as a file written back over its delete is, rather than as it
/// was, since its rename was a delete and an add.
#[tokio::test]
async fn a_merged_file_renamed_back() -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    rename(&ws, "n.txt", "n2.txt").await?;
    rename(&ws, "n2.txt", "n.txt").await?;
    assert_recorded(&mut ws, &["n.txt: Changed"]).await
}

/// A folder the merge deleted, made again, with what's renamed in it, out of it or to it.
mod in_a_deleted_folder_made_again {
    use super::*;

    /// The folder made again, holding `e.txt` again.
    async fn made_again() -> Result<TestWorkspace, anyhow::Error> {
        let mut ws = applied().await?;
        add_in_new_folder(&ws, "b/d/e.txt").await?;
        assert_recorded(&mut ws, &["b/d/: Add", "b/d/e.txt: Add"]).await?;
        Ok(ws)
    }

    #[tokio::test]
    async fn a_file_in_it() -> Result<(), anyhow::Error> {
        let mut ws = made_again().await?;
        rename(&ws, "b/d/e.txt", "b/d/e2.txt").await?;
        assert_recorded(&mut ws, &["b/d/: Add", "b/d/e2.txt: Add"]).await
    }

    /// Out of it: the name the merge deleted is free again
    #[tokio::test]
    async fn the_folder() -> Result<(), anyhow::Error> {
        let mut ws = made_again().await?;
        rename(&ws, "b/d", "b/d2").await?;
        assert_recorded(&mut ws, &["b/d2/: Add", "b/d2/e.txt: Add"]).await
    }

    /// A file written where the merge deleted one, renamed before the watcher recorded it, is new: the committed file
    /// at its old path is the one the merge deleted, not a file to keep track of a rename of
    #[tokio::test]
    async fn a_file_not_recorded_yet() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.mkdir("b/d")?;
        add_file(&ws.dir, &ws.path("b/d"), rp("b/d")).await?;
        assert_recorded(&mut ws, &["b/d/: Add"]).await?;
        ws.write("b/d/e.txt", "local")?;
        rename(&ws, "b/d/e.txt", "b/d/e2.txt").await?;
        assert_recorded(&mut ws, &["b/d/: Add", "b/d/e2.txt: Add"]).await
    }

    /// A new folder renamed to the deleted folder's name is new there too
    #[tokio::test]
    async fn a_new_folder_renamed_to_it() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        add_in_new_folder(&ws, "b/z/y.txt").await?;
        assert_recorded(&mut ws, &["b/z/: Add", "b/z/y.txt: Add"]).await?;
        rename(&ws, "b/z", "b/d").await?;
        assert_recorded(&mut ws, &["b/d/: Add", "b/d/y.txt: Add"]).await
    }

    /// A deleted file's name in it, taken by a new file
    #[tokio::test]
    async fn a_new_file_renamed_to_a_deleted_file_s_name() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        add_in_new_folder(&ws, "b/d/y.txt").await?;
        rename(&ws, "b/d/y.txt", "b/d/e.txt").await?;
        assert_recorded(&mut ws, &["b/d/: Add", "b/d/e.txt: Add"]).await
    }
}

/// A folder the merge changed into a file, and a file it changed into a folder, each renamed.
mod changed_kind {
    use super::*;

    #[tokio::test]
    async fn a_folder_made_a_file() -> Result<(), anyhow::Error> {
        let mut ws = applied_from(&base_tree().without("b/d").file("b/d", "d")).await?;
        assert_eq!(ws.merged().await?, ["b/d: Changed", "b/d/e.txt: Delete"]);
        rename(&ws, "b/d", "b/d2").await?;
        assert_recorded(&mut ws, &["b/d: Delete", "b/d2: Add"]).await
    }

    /// What the merge added in it is deleted with it
    #[tokio::test]
    async fn a_file_made_a_folder() -> Result<(), anyhow::Error> {
        let mut ws = applied_from(&base_tree().without("f.txt").file("f.txt/x.txt", "x")).await?;
        assert_eq!(ws.merged().await?, ["f.txt/: Changed", "f.txt/x.txt: Add"]);
        rename(&ws, "f.txt", "f2.txt").await?;
        assert_recorded(&mut ws, &["f.txt/: Delete", "f.txt/x.txt: Delete", "f2.txt/: Add", "f2.txt/x.txt: Add"]).await
    }
}

/// What the merge wrote is tracked, so a rule ignoring its new name only keeps that out.
mod ignored {
    use super::*;

    fn ancestor() -> Tree {
        base_tree().file(".pvcsignore", "*.log")
    }

    #[rstest]
    #[case::an_added_file_to_an_ignored_name("n.txt", "n.log", &["n.txt: Delete"])]
    #[case::an_ignored_added_file_to_another_ignored_name("x.log", "y.log", &["x.log: Delete"])]
    #[case::an_ignored_added_file_to_a_name_not_ignored("x.log", "x.txt", &["x.log: Delete", "x.txt: Add"])]
    #[tokio::test]
    async fn renamed(#[case] from: &str, #[case] to: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let incoming = ancestor().file("n.txt", "n").file("x.log", "x");
        let (mut ws, _) = TestWorkspace::merging(&ancestor(), &ancestor().file("w.txt", "w"), &incoming).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["n.txt: Add", "x.log: Add"]);
        rename(&ws, from, to).await?;
        assert_recorded(&mut ws, pending).await
    }
}

/// While the merge is being resolved, a resolved conflict is merged, whichever side it keeps.
#[rstest]
#[case::keeping_incoming(ConflictResolution::KeepIncoming)]
#[case::keeping_the_workspaces(ConflictResolution::KeepWorkspace)]
#[tokio::test]
async fn a_resolved_file_while_resolving(#[case] resolution: ConflictResolution) -> Result<(), anyhow::Error> {
    let workspace = workspace_tree().file("a.txt", "workspace");
    let incoming = incoming_tree().file("a.txt", "incoming");
    let (mut ws, _) = TestWorkspace::merging(&base_tree(), &workspace, &incoming).await?;
    resolve_conflicts(&ws.dir, &[rp("a.txt")], resolution).await?;
    assert_eq!(ws.merged().await?, [format!("a.txt: Changed ({resolution:?})")]);
    rename(&ws, "a.txt", "a2.txt").await?;
    assert_recorded(&mut ws, &["a.txt: Delete", "a2.txt: Add"]).await
}
