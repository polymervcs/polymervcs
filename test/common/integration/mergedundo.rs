//! `undo` of pending changes made on top of a merge: what the merge wrote is the base a change is undone to, as
//! what's committed is elsewhere, and what it deleted stays deleted. The merged files themselves are never changed.
//!
//! Each test records the changes (by `refresh_pending`, or as the GUI's watcher does), undoes them, and checks the disk
//! is as the merge left it with nothing pending, that the oracle agrees, and that `refresh_pending` then finds nothing.
//!
//! Each merge starts from `TestWorkspace::merging`, which skips the server, with every blob already cached.

use rstest::rstest;

use common::{
    client::merge::{apply_merge, resolve_conflicts},
    db::op::merge::ConflictResolution,
    testing::{TestWorkspace, Tree, rp},
    workspace::op::{
        addfile::add_file,
        changefile::change_file,
        deletefile::delete_file,
        pending::{refresh_pending, update_pending_file_to_be_committed},
        renamefile::rename_file,
        undo::undo,
    },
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

/// What's on disk once `incoming_tree`'s merge is applied.
fn merged_tree() -> Tree {
    incoming_tree().file("w.txt", "w")
}

/// A workspace with `incoming`'s merge applied, and nothing pending.
async fn applied_from(ancestor: &Tree, workspace: &Tree, incoming: &Tree) -> Result<TestWorkspace, anyhow::Error> {
    let (ws, _) = TestWorkspace::merging(ancestor, workspace, incoming).await?;
    apply_merge(&ws.dir).await?;
    assert!(ws.pending().await?.is_empty());
    Ok(ws)
}

/// A workspace with the incoming tree's merge applied, and nothing pending.
async fn applied() -> Result<TestWorkspace, anyhow::Error> {
    let ws = applied_from(&base_tree(), &workspace_tree(), &incoming_tree()).await?;
    assert_eq!(ws.merged().await?, MERGED);
    assert_eq!(ws.disk_tree()?, merged_tree());
    Ok(ws)
}

/// Checks `pending` is pending, then undoes everything and checks the disk is `disk` with nothing pending, the merged
/// files are as they were, the oracle agrees, and `refresh_pending` then finds nothing.
async fn assert_undone(ws: &mut TestWorkspace, pending: &[&str], disk: &Tree) -> Result<(), anyhow::Error> {
    assert_eq!(ws.pending().await?, pending);
    let merged = ws.merged().await?;
    undo(ws.dir.clone()).await?;
    assert_eq!(ws.disk_tree()?, *disk);
    assert_eq!(ws.pending().await?, Vec::<String>::new());
    assert_eq!(ws.merged().await?, merged, "undo changed the merged files");
    ws.check_disk().await?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, Vec::<String>::new(), "refresh_pending found something after the undo");
    Ok(())
}

/// Renames on disk, then tells `rename_file`, as the watcher does.
async fn rename(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &rp(from), rp(to)).await
}

async fn not_to_be_committed(ws: &TestWorkspace, paths: &[&str]) -> Result<(), anyhow::Error> {
    for path in paths {
        update_pending_file_to_be_committed(&ws.dir, false, rp(path)).await?;
    }
    Ok(())
}

/// A change made after the merge was applied, recorded by `refresh_pending`, undone back to what the merge wrote.
#[rstest]
#[case::an_added_file_edited("n.txt edited", &["n.txt: Changed"])]
#[case::a_changed_file_edited("b/c.txt edited", &["b/c.txt: Changed"])]
#[case::a_file_in_an_added_folder_edited("new/x.txt edited", &["new/x.txt: Changed"])]
#[case::an_added_file_deleted("n.txt deleted", &["n.txt: Delete"])]
#[case::a_changed_file_deleted("b/c.txt deleted", &["b/c.txt: Delete"])]
#[case::a_file_in_an_added_folder_deleted("new/x.txt deleted", &["new/x.txt: Delete"])]
#[case::an_added_empty_folder_deleted("new/empty deleted", &["new/empty/: Delete"])]
#[case::an_added_folder_deleted("new deleted", &["new/: Delete", "new/empty/: Delete", "new/x.txt: Delete"])]
#[case::an_added_file_made_a_folder("n.txt made a folder", &["n.txt/: Changed"])]
#[case::a_changed_file_made_a_folder("b/c.txt made a folder", &["b/c.txt/: Changed"])]
#[case::an_added_file_made_a_folder_with_a_file_in_it("n.txt made a folder with a file", &["n.txt/: Changed", "n.txt/y.txt: Add"])]
#[case::an_added_folder_made_a_file("new made a file", &["new: Changed", "new/empty/: Delete", "new/x.txt: Delete"])]
#[case::a_file_added_in_an_added_folder("new/y.txt added", &["new/y.txt: Add"])]
// What the merge deleted stays deleted: there's nothing to put back
#[case::a_deleted_file_written_again("f.txt written again", &["f.txt: Add"])]
#[case::a_deleted_folder_made_again("b/d made again", &["b/d/: Add"])]
#[case::a_deleted_folder_made_again_with_what_it_held("b/d made again with e.txt", &["b/d/: Add", "b/d/e.txt: Add"])]
#[case::a_deleted_folder_made_a_file("b/d made a file", &["b/d: Add"])]
#[case::a_committed_file_the_merge_left_edited("a.txt edited", &["a.txt: Changed"])]
#[case::a_file_added("local.txt added", &["local.txt: Add"])]
// What the merge wrote in it goes back with what's committed in it, and what it deleted in it doesn't
#[case::a_committed_folder_holding_merged_paths_deleted("b deleted", &["b/: Delete", "b/c.txt: Delete", "b/k.txt: Delete"])]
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
        "n.txt made a folder with a file" => {
            ws.remove("n.txt")?;
            ws.write("n.txt/y.txt", "local")?;
        },
        "new made a file" => {
            ws.remove("new")?;
            ws.write("new", "local")?;
        },
        "new/y.txt added" => ws.write("new/y.txt", "local")?,
        "f.txt written again" => ws.write("f.txt", "local")?,
        "b/d made again" => ws.mkdir("b/d")?,
        "b/d made again with e.txt" => ws.write("b/d/e.txt", "e")?,
        "b/d made a file" => ws.write("b/d", "local")?,
        "a.txt edited" => ws.write("a.txt", "local")?,
        "local.txt added" => ws.write("local.txt", "local")?,
        "b deleted" => ws.remove("b")?,
        _ => unreachable!("{change}"),
    }
    refresh_pending(&ws.dir).await?;
    assert_undone(&mut ws, pending, &merged_tree()).await
}

/// The same changes recorded one at a time, as the GUI's watcher records them, undone the same way.
mod through_the_watcher {
    use super::*;

    #[tokio::test]
    async fn an_added_folder_deleted() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("new")?;
        delete_file(&ws.dir, &ws.path("new")).await?;
        assert_undone(&mut ws, &["new/: Delete", "new/empty/: Delete", "new/x.txt: Delete"], &merged_tree()).await
    }

    /// The folder made again where it was deleted is back as it was, so only what it held is put back.
    #[tokio::test]
    async fn an_added_folder_deleted_then_made_again() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("new")?;
        delete_file(&ws.dir, &ws.path("new")).await?;
        ws.mkdir("new")?;
        add_file(&ws.dir, &ws.path("new"), rp("new")).await?;
        assert_undone(&mut ws, &["new/empty/: Delete", "new/x.txt: Delete"], &merged_tree()).await
    }

    #[tokio::test]
    async fn an_added_folder_deleted_then_made_again_with_a_file_written() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("new")?;
        delete_file(&ws.dir, &ws.path("new")).await?;
        ws.mkdir("new")?;
        add_file(&ws.dir, &ws.path("new"), rp("new")).await?;
        ws.write("new/x.txt", "local")?;
        add_file(&ws.dir, &ws.path("new/x.txt"), rp("new/x.txt")).await?;
        assert_undone(&mut ws, &["new/empty/: Delete", "new/x.txt: Changed"], &merged_tree()).await
    }

    #[tokio::test]
    async fn a_committed_folder_holding_merged_paths_deleted() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("b")?;
        delete_file(&ws.dir, &ws.path("b")).await?;
        assert_undone(&mut ws, &["b/: Delete", "b/c.txt: Delete", "b/k.txt: Delete"], &merged_tree()).await
    }

    #[tokio::test]
    async fn an_added_file_made_a_folder() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("n.txt")?;
        ws.mkdir("n.txt")?;
        change_file(&ws.dir, &ws.path("n.txt")).await?;
        assert_undone(&mut ws, &["n.txt/: Changed"], &merged_tree()).await
    }

    #[tokio::test]
    async fn a_changed_file_edited() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("b/c.txt", "local")?;
        change_file(&ws.dir, &ws.path("b/c.txt")).await?;
        assert_undone(&mut ws, &["b/c.txt: Changed"], &merged_tree()).await
    }

    #[tokio::test]
    async fn a_merged_file_deleted_then_written_again() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("n.txt")?;
        delete_file(&ws.dir, &ws.path("n.txt")).await?;
        ws.write("n.txt", "local")?;
        add_file(&ws.dir, &ws.path("n.txt"), rp("n.txt")).await?;
        assert_undone(&mut ws, &["n.txt: Changed"], &merged_tree()).await
    }

    #[tokio::test]
    async fn a_deleted_file_written_again() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("f.txt", "local")?;
        add_file(&ws.dir, &ws.path("f.txt"), rp("f.txt")).await?;
        assert_undone(&mut ws, &["f.txt: Add"], &merged_tree()).await
    }

    #[tokio::test]
    async fn a_deleted_folder_made_again() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("b/d/e.txt", "e")?;
        add_file(&ws.dir, &ws.path("b/d"), rp("b/d")).await?;
        assert_undone(&mut ws, &["b/d/: Add", "b/d/e.txt: Add"], &merged_tree()).await
    }
}

/// A rename of a merged path is a delete and an add, so undoing it takes the add away and puts back what the merge
/// wrote.
#[rstest]
#[case::an_added_file("n.txt", "n2.txt", &["n.txt: Delete", "n2.txt: Add"])]
#[case::a_changed_file("b/c.txt", "b/c2.txt", &["b/c.txt: Delete", "b/c2.txt: Add"])]
#[case::an_added_folder("new", "new2", &["new/: Delete", "new/empty/: Delete", "new/x.txt: Delete", "new2/: Add", "new2/empty/: Add", "new2/x.txt: Add"])]
#[case::a_committed_folder_holding_merged_paths("b", "b2", &["b/: Delete", "b/c.txt: Delete", "b/k.txt: Delete", "b2/: Add", "b2/c.txt: Add", "b2/k.txt: Add"])]
#[case::a_committed_file_to_a_deleted_file_s_name("a.txt", "f.txt", &["a.txt: Delete", "f.txt: Add"])]
#[case::a_committed_file_over_an_added_one("a.txt", "n.txt", &["a.txt: Delete", "n.txt: Changed"])]
#[case::an_added_file_over_a_committed_one("n.txt", "a.txt", &["a.txt: Changed", "n.txt: Delete"])]
#[case::a_committed_file_over_a_changed_one("b/k.txt", "b/c.txt", &["b/c.txt: Changed", "b/k.txt: Delete"])]
// Away from what the merge touched, a rename is still one
#[case::a_file_beside_merged_ones("b/k.txt", "b/k2.txt", &["b/k2.txt: Renamed from b/k.txt"])]
#[tokio::test]
async fn renamed(#[case] from: &str, #[case] to: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    rename(&ws, from, to).await?;
    assert_undone(&mut ws, pending, &merged_tree()).await
}

/// A merged file renamed, then changed: both undone.
#[tokio::test]
async fn a_merged_file_renamed_then_edited() -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    rename(&ws, "n.txt", "n2.txt").await?;
    ws.write("n2.txt", "local")?;
    change_file(&ws.dir, &ws.path("n2.txt")).await?;
    assert_undone(&mut ws, &["n.txt: Delete", "n2.txt: Add"], &merged_tree()).await
}

/// A folder the merge changed into a file, and a file it changed into a folder, each changed again.
mod changed_kind {
    use super::*;

    fn folder_made_a_file() -> Tree {
        base_tree().without("b/d").file("b/d", "d")
    }

    fn file_made_a_folder() -> Tree {
        base_tree().without("f.txt").file("f.txt/x.txt", "x")
    }

    #[rstest]
    #[case::edited("edited", &["b/d: Changed"])]
    #[case::deleted("deleted", &["b/d: Delete"])]
    #[case::made_a_folder_again("made a folder again", &["b/d/: Changed", "b/d/e.txt: Add"])]
    #[tokio::test]
    async fn a_folder_made_a_file(#[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = applied_from(&base_tree(), &workspace_tree(), &folder_made_a_file()).await?;
        assert_eq!(ws.merged().await?, ["b/d: Changed", "b/d/e.txt: Delete"]);
        let disk = ws.disk_tree()?;
        match change {
            "edited" => ws.write("b/d", "local")?,
            "deleted" => ws.remove("b/d")?,
            "made a folder again" => {
                ws.remove("b/d")?;
                ws.write("b/d/e.txt", "e")?;
            },
            _ => unreachable!("{change}"),
        }
        refresh_pending(&ws.dir).await?;
        assert_undone(&mut ws, pending, &disk).await
    }

    #[rstest]
    #[case::a_file_added_in_it("a file added in it", &["f.txt/y.txt: Add"])]
    #[case::its_file_edited("its file edited", &["f.txt/x.txt: Changed"])]
    #[case::deleted("deleted", &["f.txt/: Delete", "f.txt/x.txt: Delete"])]
    #[case::made_a_file_again("made a file again", &["f.txt: Changed", "f.txt/x.txt: Delete"])]
    #[tokio::test]
    async fn a_file_made_a_folder(#[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = applied_from(&base_tree(), &workspace_tree(), &file_made_a_folder()).await?;
        assert_eq!(ws.merged().await?, ["f.txt/: Changed", "f.txt/x.txt: Add"]);
        let disk = ws.disk_tree()?;
        match change {
            "a file added in it" => ws.write("f.txt/y.txt", "y")?,
            "its file edited" => ws.write("f.txt/x.txt", "local")?,
            "deleted" => ws.remove("f.txt")?,
            "made a file again" => {
                ws.remove("f.txt")?;
                ws.write("f.txt", "local")?;
            },
            _ => unreachable!("{change}"),
        }
        refresh_pending(&ws.dir).await?;
        assert_undone(&mut ws, pending, &disk).await
    }
}

/// What the merge wrote is tracked, so a change to it is undone even where an ignore rule matches it.
mod ignored {
    use super::*;

    fn ancestor() -> Tree {
        base_tree().file(".pvcsignore", "*.log")
    }

    #[rstest]
    #[case::edited("edited", &["x.log: Changed"])]
    #[case::deleted("deleted", &["x.log: Delete"])]
    #[tokio::test]
    async fn an_added_file_an_ignore_rule_matches(#[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = applied_from(&ancestor(), &ancestor().file("w.txt", "w"), &ancestor().file("x.log", "x")).await?;
        assert_eq!(ws.merged().await?, ["x.log: Add"]);
        let disk = ws.disk_tree()?;
        match change {
            "edited" => ws.write("x.log", "local")?,
            "deleted" => ws.remove("x.log")?,
            _ => unreachable!("{change}"),
        }
        refresh_pending(&ws.dir).await?;
        assert_undone(&mut ws, pending, &disk).await
    }

    /// A rule the merge wrote, edited and undone: what it ignores again is left alone, and what it stopped ignoring
    /// is new until then.
    #[tokio::test]
    async fn a_rule_the_merge_added_edited() -> Result<(), anyhow::Error> {
        let mut ws = applied_from(&base_tree(), &workspace_tree(), &base_tree().file(".pvcsignore", "*.log")).await?;
        assert_eq!(ws.merged().await?, [".pvcsignore: Add"]);
        ws.write("local.log", "log")?;
        let disk = ws.disk_tree()?;
        ws.write(".pvcsignore", "")?;
        refresh_pending(&ws.dir).await?;
        assert_undone(&mut ws, &[".pvcsignore: Changed", "local.log: Add"], &disk).await
    }
}

/// Some changes marked not to be committed are kept, and the rest undone back to what the merge wrote.
mod partly {
    use super::*;

    /// Checks `pending` is pending, undoes what's to be committed, and checks `left` is left pending, the disk is
    /// `disk`, the merged files are as they were, the oracle agrees, and `refresh_pending` then changes nothing.
    async fn assert_partly_undone(ws: &mut TestWorkspace, pending: &[&str], left: &[&str], disk: &Tree) -> Result<(), anyhow::Error> {
        assert_eq!(ws.pending().await?, pending);
        let merged = ws.merged().await?;
        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, *disk);
        assert_eq!(ws.pending().await?, left);
        assert_eq!(ws.merged().await?, merged, "undo changed the merged files");
        ws.check_disk().await?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, left, "refresh_pending changed the pending files");
        Ok(())
    }

    #[tokio::test]
    async fn edits_of_merged_files() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("n.txt", "local")?;
        ws.write("b/c.txt", "local")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, &["b/c.txt"]).await?;
        let disk = merged_tree().file("b/c.txt", "local");
        assert_partly_undone(&mut ws, &["b/c.txt: Changed (not to be committed)", "n.txt: Changed"], &["b/c.txt: Changed (not to be committed)"], &disk).await
    }

    /// The folder goes back, as what's kept can't be without it, with what the merge wrote in it but the kept delete
    #[tokio::test]
    async fn an_added_folder_deleted_keeping_a_file_s_delete() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("new")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, &["new/x.txt"]).await?;
        let disk = merged_tree().without("new/x.txt");
        assert_partly_undone(&mut ws, &["new/: Delete", "new/empty/: Delete", "new/x.txt: Delete (not to be committed)"], &["new/x.txt: Delete (not to be committed)"], &disk).await
    }

    /// The same with a committed folder holding what the merge wrote
    #[tokio::test]
    async fn a_committed_folder_deleted_keeping_a_merged_file_s_delete() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.remove("b")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, &["b/c.txt"]).await?;
        let disk = merged_tree().without("b/c.txt");
        assert_partly_undone(&mut ws, &["b/: Delete", "b/c.txt: Delete (not to be committed)", "b/k.txt: Delete"], &["b/c.txt: Delete (not to be committed)"], &disk).await
    }

    /// A folder the merge deleted, made again with a file kept in it, stays with it
    #[tokio::test]
    async fn a_deleted_folder_made_again_keeping_a_file_in_it() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        ws.write("b/d/e.txt", "e")?;
        ws.write("b/d/y.txt", "y")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, &["b/d/y.txt"]).await?;
        let disk = merged_tree().file("b/d/y.txt", "y");
        assert_partly_undone(&mut ws, &["b/d/: Add", "b/d/e.txt: Add", "b/d/y.txt: Add (not to be committed)"], &["b/d/: Add", "b/d/y.txt: Add (not to be committed)"], &disk).await
    }

    /// A rename of a merged file, with its delete kept: the add is undone, and what the merge wrote stays deleted
    #[tokio::test]
    async fn a_renamed_merged_file_keeping_its_delete() -> Result<(), anyhow::Error> {
        let mut ws = applied().await?;
        rename(&ws, "n.txt", "n2.txt").await?;
        not_to_be_committed(&ws, &["n.txt"]).await?;
        let disk = merged_tree().without("n.txt");
        assert_partly_undone(&mut ws, &["n.txt: Delete (not to be committed)", "n2.txt: Add"], &["n.txt: Delete (not to be committed)"], &disk).await
    }
}

/// While the merge is being resolved, a resolved conflict is undone back to its resolution, and anything else back to
/// what's committed, as the clean files aren't written until the merge is applied.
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
    #[case::keeping_incoming_edited(ConflictResolution::KeepIncoming, "a.txt edited", &["a.txt: Changed"])]
    #[case::keeping_incoming_deleted(ConflictResolution::KeepIncoming, "a.txt deleted", &["a.txt: Delete"])]
    #[case::keeping_incoming_made_a_folder(ConflictResolution::KeepIncoming, "a.txt made a folder", &["a.txt/: Changed"])]
    #[case::keeping_the_workspaces_edited(ConflictResolution::KeepWorkspace, "a.txt edited", &["a.txt: Changed"])]
    #[case::keeping_the_workspaces_deleted(ConflictResolution::KeepWorkspace, "a.txt deleted", &["a.txt: Delete"])]
    #[case::a_clean_file_s_path_edited(ConflictResolution::KeepIncoming, "b/c.txt edited", &["b/c.txt: Changed"])]
    #[case::a_clean_file_s_path_deleted(ConflictResolution::KeepIncoming, "f.txt deleted", &["f.txt: Delete"])]
    #[tokio::test]
    async fn a_change(#[case] resolution: ConflictResolution, #[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = resolved(resolution).await?;
        assert_eq!(ws.merged().await?, [format!("a.txt: Changed ({resolution:?})")]);
        let disk = ws.disk_tree()?;
        match change {
            "a.txt edited" => ws.write("a.txt", "local")?,
            "a.txt deleted" => ws.remove("a.txt")?,
            "a.txt made a folder" => {
                ws.remove("a.txt")?;
                ws.mkdir("a.txt")?;
            },
            "b/c.txt edited" => ws.write("b/c.txt", "local")?,
            "f.txt deleted" => ws.remove("f.txt")?,
            _ => unreachable!("{change}"),
        }
        refresh_pending(&ws.dir).await?;
        assert_undone(&mut ws, pending, &disk).await?;
        // And then the merge is applied as it would have been
        apply_merge(&ws.dir).await?;
        let resolved = match resolution {
            ConflictResolution::KeepWorkspace => "workspace",
            _ => "incoming",
        };
        assert_eq!(ws.disk_tree()?, merged_tree().file("a.txt", resolved));
        ws.check_disk().await
    }
}
