//! `refresh_ignored` over a merge: what the merge wrote is tracked, as committed files are, so a rule that matches it
//! doesn't take it out of the merge, while a pending add on top of the merge is dropped like any other once a rule
//! ignores it. What the merge deleted is gone, so a folder left or made again where it was is new, and is added once
//! nothing ignores it. A `.pvcsignore` the merge writes changes the rules as any other write of it does.
//!
//! Each test follows the change to a `.pvcsignore` as the GUI's watcher does (the file's own change recorded, then
//! `refresh_ignored` on its folder), and checks the merged files are unchanged, that the oracle agrees, and that
//! `refresh_pending` then changes nothing.
//!
//! Each merge starts from `TestWorkspace::merging`, which skips the server, with every blob already cached.

use rstest::rstest;

use common::{
    client::merge::apply_merge,
    testing::{TestWorkspace, Tree, rp},
    workspace::op::{
        addfile::add_file,
        deletefile::delete_file,
        pending::refresh_pending,
        refreshignored::{ignore_rules_folder, refresh_ignored},
    },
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
    Ok(ws)
}

/// Writes the `.pvcsignore` at `path` and follows it as the GUI's watcher does: records the change to the file, then
/// refreshes what's ignored in its folder.
async fn write_rules(ws: &TestWorkspace, path: &str, rules: &str) -> Result<(), anyhow::Error> {
    ws.write(path, rules)?;
    add_file(&ws.dir, &ws.path(path), rp(path)).await?;
    refresh_ignored(&ws.dir, &ignore_rules_folder(&rp(path)).unwrap()).await
}

/// Deletes the `.pvcsignore` at `path` and follows it as the GUI's watcher does.
async fn delete_rules(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    ws.remove(path)?;
    delete_file(&ws.dir, &ws.path(path)).await?;
    refresh_ignored(&ws.dir, &ignore_rules_folder(&rp(path)).unwrap()).await
}

/// Checks `pending` is pending, the merged files are `merged`, the oracle agrees, and `refresh_pending` then changes
/// neither.
async fn assert_refreshed(ws: &mut TestWorkspace, pending: &[&str], merged: &[&str]) -> Result<(), anyhow::Error> {
    assert_eq!(ws.pending().await?, pending);
    assert_eq!(ws.merged().await?, merged, "refreshing what's ignored changed the merged files");
    ws.check_disk().await?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
    assert_eq!(ws.merged().await?, merged, "refresh_pending changed the merged files");
    Ok(())
}

/// A rule written after the merge was applied that matches what it wrote: tracked, so nothing changes.
#[rstest]
#[case::an_added_file("n.txt")]
#[case::an_added_folder("new/")]
#[case::a_file_in_an_added_folder("x.txt")]
#[case::an_empty_folder_in_an_added_folder("empty/")]
#[case::a_changed_file("c.txt")]
#[case::every_file_and_the_added_folder("*.txt\nnew/")]
#[tokio::test]
async fn a_new_rule_matching_what_the_merge_wrote(#[case] rules: &str) -> Result<(), anyhow::Error> {
    let mut ws = applied().await?;
    write_rules(&ws, ".pvcsignore", rules).await?;
    assert_refreshed(&mut ws, &[".pvcsignore: Add"], &MERGED).await
}

/// A rule written after the merge was applied that matches a change made on top of it since.
mod a_new_rule_matching_a_change_since {
    use super::*;

    /// The change, recorded by `refresh_pending`.
    async fn changed(change: &str, pending: &[&str]) -> Result<TestWorkspace, anyhow::Error> {
        let ws = applied().await?;
        match change {
            "n.txt edited" => ws.write("n.txt", "local")?,
            "n.txt deleted" => ws.remove("n.txt")?,
            "new/y.txt added" => ws.write("new/y.txt", "y")?,
            "new/sub/y.txt added" => ws.write("new/sub/y.txt", "y")?,
            "f.txt written again" => ws.write("f.txt", "local")?,
            "b/d made again" => ws.mkdir("b/d")?,
            "b/d made again with e.txt" => ws.write("b/d/e.txt", "e")?,
            "b/d made a file" => ws.write("b/d", "d")?,
            _ => unreachable!("{change}"),
        }
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, pending);
        Ok(ws)
    }

    /// A change to what the merge wrote is a change to something tracked, so it stays.
    #[rstest]
    #[case::an_added_file_edited("n.txt edited", &["n.txt: Changed"], "n.txt")]
    #[case::an_added_file_deleted("n.txt deleted", &["n.txt: Delete"], "n.txt")]
    #[tokio::test]
    async fn of_what_the_merge_wrote(#[case] change: &str, #[case] pending: &[&str], #[case] rules: &str) -> Result<(), anyhow::Error> {
        let mut ws = changed(change, pending).await?;
        write_rules(&ws, ".pvcsignore", rules).await?;
        let expected = [&[".pvcsignore: Add"], pending].concat();
        assert_refreshed(&mut ws, &expected, &MERGED).await
    }

    /// What's added since is untracked, and no longer pending once it's ignored, wherever it is.
    #[rstest]
    #[case::a_file_added_in_an_added_folder("new/y.txt added", &["new/y.txt: Add"], "y.txt")]
    #[case::a_file_added_in_an_added_folder_ignored_with_it("new/y.txt added", &["new/y.txt: Add"], "new/")]
    #[case::a_folder_added_in_an_added_folder("new/sub/y.txt added", &["new/sub/: Add", "new/sub/y.txt: Add"], "sub/")]
    #[case::a_folder_added_in_an_added_folder_ignored_with_it("new/sub/y.txt added", &["new/sub/: Add", "new/sub/y.txt: Add"], "new/")]
    #[case::a_deleted_file_written_again("f.txt written again", &["f.txt: Add"], "f.txt")]
    // What the folder held is still merged as deleted: what's in it now is new, so ignored with it
    #[case::a_deleted_folder_made_again("b/d made again", &["b/d/: Add"], "d/")]
    #[case::a_deleted_folder_made_again_with_what_it_held("b/d made again with e.txt", &["b/d/: Add", "b/d/e.txt: Add"], "d/")]
    #[case::a_file_written_again_in_a_deleted_folder_made_again("b/d made again with e.txt", &["b/d/: Add", "b/d/e.txt: Add"], "e.txt")]
    #[case::a_deleted_folder_made_a_file("b/d made a file", &["b/d: Add"], "d")]
    #[tokio::test]
    async fn added_since(#[case] change: &str, #[case] pending: &[&str], #[case] rules: &str) -> Result<(), anyhow::Error> {
        let mut ws = changed(change, pending).await?;
        write_rules(&ws, ".pvcsignore", rules).await?;
        let mut expected = vec![".pvcsignore: Add"];
        // Only the file is ignored, so the folder it's in stays
        if rules == "e.txt" { expected.push("b/d/: Add"); }
        assert_refreshed(&mut ws, &expected, &MERGED).await
    }
}

/// A rule taken away after the merge was applied: what it ignored and isn't tracked is added, but not what the merge
/// wrote, which was tracked already.
mod a_rule_taken_away {
    use super::*;

    fn ancestor() -> Tree {
        base_tree().file(".pvcsignore", "*.log\n")
    }

    #[tokio::test]
    async fn what_the_merge_wrote() -> Result<(), anyhow::Error> {
        let incoming = ancestor().file("x.log", "x").file("logs/y.log", "y");
        let mut ws = applied_from(&ancestor(), &ancestor().file("w.txt", "w"), &incoming).await?;
        let merged = ["logs/: Add", "logs/y.log: Add", "x.log: Add"];
        assert_eq!(ws.merged().await?, merged);
        delete_rules(&ws, ".pvcsignore").await?;
        assert_refreshed(&mut ws, &[".pvcsignore: Delete"], &merged).await
    }

    /// Beside what the merge wrote, in an added folder and in a changed one.
    #[tokio::test]
    async fn untracked_files_beside_what_the_merge_wrote() -> Result<(), anyhow::Error> {
        let incoming = ancestor().file("new/x.txt", "x").file("b/c.txt", "incoming");
        let mut ws = applied_from(&ancestor(), &ancestor().file("w.txt", "w"), &incoming).await?;
        let merged = ["b/c.txt: Changed", "new/: Add", "new/x.txt: Add"];
        assert_eq!(ws.merged().await?, merged);
        ws.write("new/debug.log", "log")?;
        ws.write("b/debug.log", "log")?;
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());

        delete_rules(&ws, ".pvcsignore").await?;
        assert_refreshed(&mut ws, &[".pvcsignore: Delete", "b/debug.log: Add", "new/debug.log: Add"], &merged).await
    }

    /// The folders a merged folder delete leaves holding only ignored files are new, and come back with them, whether
    /// `refresh_pending` had recorded them or not.
    #[rstest]
    #[case::not_recorded(false)]
    #[case::recorded(true)]
    #[tokio::test]
    async fn files_left_in_a_deleted_folder(#[case] recorded: bool) -> Result<(), anyhow::Error> {
        let (mut ws, _) = TestWorkspace::merging(&ancestor(), &ancestor().file("w.txt", "w"), &ancestor().without("b")).await?;
        ws.write("b/d/debug.log", "log")?;
        apply_merge(&ws.dir).await?;
        let merged = ["b/: Delete", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete"];
        assert_eq!(ws.merged().await?, merged);
        assert_eq!(ws.disk_tree()?, ancestor().without("b").file("w.txt", "w").file("b/d/debug.log", "log"));
        if recorded {
            refresh_pending(&ws.dir).await?;
            assert_eq!(ws.pending().await?, ["b/: Add", "b/d/: Add"]);
        }

        delete_rules(&ws, ".pvcsignore").await?;
        assert_refreshed(&mut ws, &[".pvcsignore: Delete", "b/: Add", "b/d/: Add", "b/d/debug.log: Add"], &merged).await
    }
}

/// A `.pvcsignore` the merge writes changes the rules once it's applied, and the watcher refreshes what's ignored when
/// it sees the write. The untracked files the rules ignored before are on disk from before the merge.
mod a_rule_the_merge_writes {
    use super::*;

    fn ancestor() -> Tree {
        base_tree().file(".pvcsignore", "*.log\n*.tmp\n")
    }

    /// Applies the merge of `incoming` with untracked `x.log` and `y.tmp` on disk, then refreshes what's ignored in the
    /// root, as the watcher does after the merge writes or deletes the `.pvcsignore` there.
    async fn applied_with_ignored_files(incoming: &Tree, merged: &[&str]) -> Result<TestWorkspace, anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&ancestor(), &ancestor().file("w.txt", "w"), incoming).await?;
        ws.write("x.log", "x")?;
        ws.write("y.tmp", "y")?;
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, merged);
        refresh_ignored(&ws.dir, &rp("")).await?;
        Ok(ws)
    }

    #[tokio::test]
    async fn changed() -> Result<(), anyhow::Error> {
        let merged = [".pvcsignore: Changed"];
        let mut ws = applied_with_ignored_files(&ancestor().file(".pvcsignore", "*.tmp\n"), &merged).await?;
        assert_refreshed(&mut ws, &["x.log: Add"], &merged).await
    }

    #[tokio::test]
    async fn deleted() -> Result<(), anyhow::Error> {
        let merged = [".pvcsignore: Delete"];
        let mut ws = applied_with_ignored_files(&ancestor().without(".pvcsignore"), &merged).await?;
        assert_refreshed(&mut ws, &["x.log: Add", "y.tmp: Add"], &merged).await
    }

    /// A rule the merge adds matching what it adds beside it: tracked, so still merged.
    #[tokio::test]
    async fn added_beside_what_it_ignores() -> Result<(), anyhow::Error> {
        let incoming = ancestor().file("new/.pvcsignore", "*\n").file("new/z.txt", "z");
        let merged = ["new/: Add", "new/.pvcsignore: Add", "new/z.txt: Add"];
        let mut ws = applied_with_ignored_files(&incoming, &merged).await?;
        refresh_ignored(&ws.dir, &rp("new")).await?;
        assert_refreshed(&mut ws, &[], &merged).await
    }
}
