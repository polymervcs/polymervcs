//! Pending changes made on top of a merge, recorded by `refresh_pending` or, as the GUI's watcher records them, by
//! `add_file`, `change_file` and `delete_file`: what the merge wrote is there as committed files are, so a change to it
//! since is recorded on top of the merged file, and what it deleted is gone, so something written there again is new.
//! The merged files themselves are never changed.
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
    workspace::op::{addfile::add_file, changefile::change_file, deletefile::delete_file, pending::refresh_pending},
};

/// Files and folders at three depths.
fn base_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .file("f.txt", "f")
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

/// A workspace with the incoming tree's merge applied, and nothing pending.
async fn applied() -> Result<TestWorkspace, anyhow::Error> {
    let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming_tree()).await?;
    apply_merge(&ws.dir).await?;
    assert_eq!(ws.merged().await?, MERGED);
    assert!(ws.pending().await?.is_empty());
    Ok(ws)
}

/// Runs `refresh_pending`, then checks it gave `pending`, left the merged files as they were, described the disk, and
/// that running it again changes nothing.
async fn assert_refreshed(ws: &mut TestWorkspace, pending: &[&str]) -> Result<(), anyhow::Error> {
    let merged = ws.merged().await?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending);
    assert_eq!(ws.merged().await?, merged, "refresh_pending changed the merged files");
    ws.check_disk().await?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "a second refresh_pending changed the pending files");
    Ok(())
}

/// The merge applied as it is, before anything changes on disk.
#[tokio::test]
async fn nothing_changed_since_the_merge() -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    ws.check_disk().await?;
    assert_refreshed(&mut ws, &[]).await
}

/// A change made after the merge was applied, to what it wrote or beside it.
#[rstest]
#[case::an_added_file_edited("n.txt edited", &["n.txt: Changed"])]
#[case::a_changed_file_edited("b/c.txt edited", &["b/c.txt: Changed"])]
#[case::a_file_in_an_added_folder_edited("new/x.txt edited", &["new/x.txt: Changed"])]
#[case::an_added_file_deleted("n.txt deleted", &["n.txt: Delete"])]
#[case::a_changed_file_deleted("b/c.txt deleted", &["b/c.txt: Delete"])]
#[case::a_file_in_an_added_folder_deleted("new/x.txt deleted", &["new/x.txt: Delete"])]
#[case::an_added_empty_folder_deleted("new/empty deleted", &["new/empty/: Delete"])]
// Everything in a deleted folder is deleted with it, what the merge wrote as much as what's committed
#[case::an_added_folder_deleted("new deleted", &["new/: Delete", "new/empty/: Delete", "new/x.txt: Delete"])]
#[case::an_added_file_made_a_folder("n.txt made a folder", &["n.txt/: Changed"])]
#[case::a_changed_file_made_a_folder("b/c.txt made a folder", &["b/c.txt/: Changed"])]
#[case::an_added_folder_made_a_file("new made a file", &["new: Changed", "new/empty/: Delete", "new/x.txt: Delete"])]
#[case::a_file_added_in_an_added_folder("new/y.txt added", &["new/y.txt: Add"])]
#[case::a_deleted_file_written_again("f.txt written again", &["f.txt: Add"])]
#[case::a_committed_file_the_merge_left_edited("a.txt edited", &["a.txt: Changed"])]
#[case::a_file_added("local.txt added", &["local.txt: Add"])]
// What the merge deleted in it is gone already, and a commit takes it as deleted with the folder
#[case::a_committed_folder_holding_merged_paths_deleted("b deleted", &["b/: Delete", "b/c.txt: Delete"])]
#[tokio::test]
async fn after_applying(#[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    match change {
        "n.txt edited" => ws.write("n.txt", "local")?,
        "b/c.txt edited" => ws.write("b/c.txt", "local")?,
        "new/x.txt edited" => ws.write("new/x.txt", "local")?,
        "n.txt deleted" => ws.remove("n.txt")?,
        "b/c.txt deleted" => ws.remove("b/c.txt")?,
        "new/x.txt deleted" => ws.remove("new/x.txt")?,
        "new/empty deleted" => ws.remove("new/empty")?,
        "new deleted" => ws.remove("new")?,
        "n.txt made a folder" => {
            ws.remove("n.txt")?;
            ws.mkdir("n.txt")?;
        },
        "b/c.txt made a folder" => {
            ws.remove("b/c.txt")?;
            ws.mkdir("b/c.txt")?;
        },
        "new made a file" => {
            ws.remove("new")?;
            ws.write("new", "local")?;
        },
        "new/y.txt added" => ws.write("new/y.txt", "local")?,
        "f.txt written again" => ws.write("f.txt", "local")?,
        "a.txt edited" => ws.write("a.txt", "local")?,
        "local.txt added" => ws.write("local.txt", "local")?,
        "b deleted" => ws.remove("b")?,
        _ => unreachable!("{change}"),
    }
    assert_refreshed(&mut ws, pending).await
}

/// A folder the merge deleted, made again.
mod a_deleted_folder_made_again {
    use super::*;

    #[tokio::test]
    async fn empty() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.mkdir("b/d")?;
        assert_refreshed(&mut ws, &["b/d/: Add"]).await
    }

    #[tokio::test]
    async fn with_what_it_held() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("b/d/e.txt", "e")?;
        assert_refreshed(&mut ws, &["b/d/: Add", "b/d/e.txt: Add"]).await
    }
}

/// A file the merge deleted, written again with what it held: still a change, as `refresh_pending` doesn't compare a
/// new file with what was deleted.
#[tokio::test]
async fn a_deleted_file_written_again_as_it_was() -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    ws.write("f.txt", "f")?;
    assert_refreshed(&mut ws, &["f.txt: Add"]).await
}

/// A merged file deleted, recorded, then written again: compared with what the merge wrote, as a committed file is.
#[rstest]
#[case::as_the_merge_wrote_it("n", &[])]
#[case::changed("local", &["n.txt: Changed"])]
#[tokio::test]
async fn a_deleted_merged_file_written_again(#[case] contents: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    ws.remove("n.txt")?;
    assert_refreshed(&mut ws, &["n.txt: Delete"]).await?;
    ws.write("n.txt", contents)?;
    assert_refreshed(&mut ws, pending).await
}

/// A merged file edited, recorded, then written back as the merge wrote it: the change stays, as one written back as
/// committed does.
#[tokio::test]
async fn a_merged_file_written_back() -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    ws.write("b/c.txt", "local")?;
    assert_refreshed(&mut ws, &["b/c.txt: Changed"]).await?;
    ws.write("b/c.txt", "incoming")?;
    assert_refreshed(&mut ws, &["b/c.txt: Changed"]).await
}

/// A folder the merge changed into a file, and a file it changed into a folder, each changed again.
mod changed_kind {
    use super::*;

    #[tokio::test]
    async fn a_folder_made_a_file_edited() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("b/d").file("b/d", "d")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["b/d: Changed", "b/d/e.txt: Delete"]);
        ws.write("b/d", "local")?;
        assert_refreshed(&mut ws, &["b/d: Changed"]).await
    }

    #[tokio::test]
    async fn a_folder_made_a_file_deleted() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("b/d").file("b/d", "d")).await?;
        apply_merge(&ws.dir).await?;
        ws.remove("b/d")?;
        assert_refreshed(&mut ws, &["b/d: Delete"]).await
    }

    #[tokio::test]
    async fn a_file_made_a_folder_with_a_file_added_in_it() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("f.txt").file("f.txt/x.txt", "x")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["f.txt/: Changed", "f.txt/x.txt: Add"]);
        ws.write("f.txt/y.txt", "y")?;
        assert_refreshed(&mut ws, &["f.txt/y.txt: Add"]).await
    }

    #[tokio::test]
    async fn a_file_made_a_folder_made_a_file_again() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().without("f.txt").file("f.txt/x.txt", "x")).await?;
        apply_merge(&ws.dir).await?;
        ws.remove("f.txt")?;
        ws.write("f.txt", "local")?;
        assert_refreshed(&mut ws, &["f.txt: Changed", "f.txt/x.txt: Delete"]).await
    }
}

/// What the merge wrote is tracked, so an ignore rule doesn't hide a change to it.
mod ignored {
    use super::*;

    fn ancestor() -> Tree {
        base_tree().file(".pvcsignore", "*.log")
    }

    #[rstest]
    #[case::untouched(None, &[])]
    #[case::edited(Some("local"), &["x.log: Changed"])]
    #[tokio::test]
    async fn an_added_file_an_ignore_rule_matches(#[case] contents: Option<&str>, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&ancestor(), &ancestor().file("w.txt", "w"), &ancestor().file("x.log", "x")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["x.log: Add"]);
        if let Some(contents) = contents { ws.write("x.log", contents)?; }
        assert_refreshed(&mut ws, pending).await
    }

    #[tokio::test]
    async fn an_added_file_an_ignore_rule_matches_deleted() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&ancestor(), &ancestor().file("w.txt", "w"), &ancestor().file("x.log", "x")).await?;
        apply_merge(&ws.dir).await?;
        ws.remove("x.log")?;
        assert_refreshed(&mut ws, &["x.log: Delete"]).await
    }

    /// A rule the merge adds applies to what's untracked, as any other rule does.
    #[tokio::test]
    async fn a_rule_the_merge_adds() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &base_tree().file(".pvcsignore", "*.log")).await?;
        apply_merge(&ws.dir).await?;
        ws.write("local.log", "log")?;
        ws.write("local.txt", "local")?;
        assert_refreshed(&mut ws, &["local.txt: Add"]).await
    }

    /// The folders left holding only ignored files aren't ignored themselves, so they're new folders, and what they
    /// held before is gone.
    #[tokio::test]
    async fn files_left_in_a_deleted_folder() -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&ancestor(), &ancestor().file("w.txt", "w"), &ancestor().without("b")).await?;
        ws.write("b/d/debug.log", "log")?;
        apply_merge(&ws.dir).await?;
        assert_refreshed(&mut ws, &["b/: Add", "b/d/: Add"]).await
    }
}

/// While the merge is being resolved, only the resolved conflicts are merged; the clean files aren't written yet.
mod while_resolving {
    use super::*;

    async fn resolved(resolution: ConflictResolution) -> Result<TestWorkspace, anyhow::Error> {
        let workspace = workspace_tree().file("a.txt", "workspace");
        let incoming = incoming_tree().file("a.txt", "incoming");
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace, &incoming).await?;
        resolve_conflicts(&ws.dir, &[rp("a.txt")], resolution).await?;
        Ok(ws)
    }

    #[rstest]
    #[case::keeping_incoming(ConflictResolution::KeepIncoming)]
    #[case::keeping_the_workspaces(ConflictResolution::KeepWorkspace)]
    #[tokio::test]
    async fn nothing_changed(#[case] resolution: ConflictResolution) -> Result<(), anyhow::Error> {
        let mut ws = resolved(resolution).await?;
        ws.check_disk().await?;
        assert_refreshed(&mut ws, &[]).await
    }

    #[rstest]
    #[case::edited("a.txt edited", &["a.txt: Changed"])]
    #[case::deleted("a.txt deleted", &["a.txt: Delete"])]
    #[case::made_a_folder("a.txt made a folder", &["a.txt/: Changed"])]
    #[case::a_change_elsewhere("w.txt edited", &["w.txt: Changed"])]
    #[tokio::test]
    async fn a_resolved_file(#[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = resolved(ConflictResolution::KeepIncoming).await?;
        match change {
            "a.txt edited" => ws.write("a.txt", "local")?,
            "a.txt deleted" => ws.remove("a.txt")?,
            "a.txt made a folder" => {
                ws.remove("a.txt")?;
                ws.mkdir("a.txt")?;
            },
            "w.txt edited" => ws.write("w.txt", "local")?,
            _ => unreachable!("{change}"),
        }
        assert_refreshed(&mut ws, pending).await
    }
}


/// The same changes recorded one at a time, as the GUI's watcher records them, give what `refresh_pending` gives.
mod through_the_watcher {
    use super::*;

    /// Checks the operations gave `pending` and left the merged files as they were, that the oracle agrees, and that
    /// `refresh_pending` then changes nothing.
    async fn assert_recorded(ws: &mut TestWorkspace, pending: &[&str]) -> Result<(), anyhow::Error> {
        assert_eq!(ws.pending().await?, pending);
        assert_eq!(ws.merged().await?, MERGED, "the operations changed the merged files");
        ws.check_disk().await?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
        Ok(())
    }

    #[tokio::test]
    async fn an_added_folder_deleted() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("new")?;
        delete_file(&ws.dir, &ws.path("new")).await?;
        assert_recorded(&mut ws, &["new/: Delete", "new/empty/: Delete", "new/x.txt: Delete"]).await
    }

    #[tokio::test]
    async fn a_committed_folder_holding_merged_paths_deleted() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("b")?;
        delete_file(&ws.dir, &ws.path("b")).await?;
        assert_recorded(&mut ws, &["b/: Delete", "b/c.txt: Delete"]).await
    }

    /// A folder made again where one was deleted is back as it was, and what it held is still deleted, until it's made
    /// again too.
    #[tokio::test]
    async fn an_added_folder_deleted_then_made_again() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("new")?;
        delete_file(&ws.dir, &ws.path("new")).await?;
        ws.mkdir("new")?;
        add_file(&ws.dir, &ws.path("new"), rp("new")).await?;
        assert_recorded(&mut ws, &["new/empty/: Delete", "new/x.txt: Delete"]).await?;
        ws.write("new/x.txt", "x")?;
        add_file(&ws.dir, &ws.path("new/x.txt"), rp("new/x.txt")).await?;
        assert_recorded(&mut ws, &["new/empty/: Delete", "new/x.txt: Changed"]).await
    }

    #[tokio::test]
    async fn an_added_file_made_a_folder() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("n.txt")?;
        ws.mkdir("n.txt")?;
        change_file(&ws.dir, &ws.path("n.txt")).await?;
        assert_recorded(&mut ws, &["n.txt/: Changed"]).await
    }

    #[tokio::test]
    async fn a_changed_file_edited() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("b/c.txt", "local")?;
        change_file(&ws.dir, &ws.path("b/c.txt")).await?;
        assert_recorded(&mut ws, &["b/c.txt: Changed"]).await
    }

    #[tokio::test]
    async fn a_deleted_file_written_again() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("f.txt", "local")?;
        add_file(&ws.dir, &ws.path("f.txt"), rp("f.txt")).await?;
        assert_recorded(&mut ws, &["f.txt: Add"]).await
    }

    #[tokio::test]
    async fn a_deleted_folder_made_again() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("b/d/e.txt", "e")?;
        add_file(&ws.dir, &ws.path("b/d"), rp("b/d")).await?;
        assert_recorded(&mut ws, &["b/d/: Add", "b/d/e.txt: Add"]).await
    }
}
