//! `move_working_parent`, which rewrites the workspace's files from one commit's tree to another's.
//!
//! Most tests commit a second tree and move the workspace to it with `move_to`, which then refreshes what's ignored in
//! the folders it gives back, as `switch` does. What's on disk is then the new tree (with whatever ignored files stayed),
//! the oracle agrees with the pending changes, and `refresh_pending` finds nothing more.

use super::*;
use crate::{
    db::commit::CommitId,
    open_db,
    testing::{TEST_WORKSPACE_ID, TestWorkspace, Tree, rp},
    workspace::op::{pending::refresh_pending, undo::undo},
};

#[tokio::test]
async fn moving_sets_when_the_files_matched() -> Result<(), anyhow::Error> {
    let tree1 = Tree::new().file("a.txt", "a").file("b.txt", "b");
    let tree2 = Tree::new().file("a.txt", "changed").file("c.txt", "c");
    let mut ws = TestWorkspace::with_tree(&tree1).await?;
    let from = ws.workspace().await?.working_parent;
    let c2 = ws.repo.commit(ws.repo.main, &tree2).await?;

    let before = jiff::Timestamp::now();
    move_working_parent(&mut open_db(&ws.dir).await?, &mut open_workspace_db(&ws.dir).await?, TEST_WORKSPACE_ID, &from, Parent::Commit(c2), &ws.dir).await?;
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

    let folders = move_working_parent(&mut open_db(&ws.dir).await?, &mut open_workspace_db(&ws.dir).await?, TEST_WORKSPACE_ID, &from_parent, Parent::Commit(c2), &ws.dir).await?;
    refresh_ignored_folders(&ws.dir, folders).await?;

    let expected = ignored.iter().fold(tree(to), |tree, (_, after)| tree.file(after, "log"));
    assert_eq!(ws.disk_tree()?, expected);
    refresh_pending(&ws.dir).await?;
    assert!(ws.pending().await?.is_empty());
    Ok(())
}

/// Moves the workspace from its working parent to `to`, then refreshes what's ignored in the folders it gives back, as
/// `switch` does. Gives those folders, sorted, each once.
async fn move_to_parent(ws: &mut TestWorkspace, to: Parent) -> Result<Vec<RepoPath>, anyhow::Error> {
    let from = ws.workspace().await?.working_parent;
    let mut folders = move_working_parent(&mut open_db(&ws.dir).await?, &mut open_workspace_db(&ws.dir).await?, TEST_WORKSPACE_ID, &from, to.clone(), &ws.dir).await?;
    assert_eq!(ws.workspace().await?.working_parent, to);
    folders.sort();
    folders.dedup();
    refresh_ignored_folders(&ws.dir, folders.clone()).await?;
    Ok(folders)
}

/// Commits `to` on `main` and moves the workspace to it, as [`move_to_parent`] does.
async fn move_to(ws: &mut TestWorkspace, to: &Tree) -> Result<Vec<RepoPath>, anyhow::Error> {
    let commit_id = ws.repo.commit(ws.repo.main, to).await?;
    move_to_parent(ws, Parent::Commit(commit_id)).await
}

/// Fails unless the oracle agrees with the pending changes, and `refresh_pending` changes none of them.
async fn assert_recorded(ws: &mut TestWorkspace) -> Result<(), anyhow::Error> {
    ws.check_disk().await?;
    let pending = ws.pending().await?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed what's pending");
    Ok(())
}

fn rps(paths: &[&str]) -> Vec<RepoPath> {
    paths.iter().map(|path| rp(path)).collect()
}

/// Committed trees, and what moving from one to the other does on disk.
mod trees {
    use super::*;

    /// Files and folders at three depths, an empty folder and an empty file.
    fn base_tree() -> Tree {
        Tree::new()
            .file("a.txt", "a")
            .file("b/c.txt", "c")
            .file("b/d/e.txt", "e")
            .dir("b/empty")
            .file("f.txt", "")
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::nothing_changed(base_tree())]
    #[case::files_added(base_tree().file("new.txt", "n").file("b/d/new.txt", "n"))]
    #[case::files_changed(base_tree().file("a.txt", "changed").file("b/d/e.txt", "changed"))]
    #[case::a_file_emptied(base_tree().file("a.txt", ""))]
    #[case::an_empty_file_filled(base_tree().file("f.txt", "filled"))]
    #[case::files_deleted(base_tree().without("a.txt").without("b/d/e.txt"))]
    #[case::a_folder_added(base_tree().file("new/x.txt", "x").file("new/sub/y.txt", "y").dir("new/empty"))]
    #[case::an_empty_folder_added(base_tree().dir("new"))]
    #[case::a_folder_deleted(base_tree().without("b"))]
    #[case::a_nested_folder_deleted(base_tree().without("b/d"))]
    #[case::an_empty_folder_deleted(base_tree().without("b/empty"))]
    #[case::a_file_made_a_folder(base_tree().without("a.txt").file("a.txt/x.txt", "x").dir("a.txt/empty"))]
    #[case::a_file_made_an_empty_folder(base_tree().without("a.txt").dir("a.txt"))]
    #[case::a_folder_made_a_file(base_tree().without("b").file("b", "now a file"))]
    #[case::a_nested_folder_made_a_file(base_tree().without("b/d").file("b/d", "now a file"))]
    #[case::an_empty_folder_made_a_file(base_tree().without("b/empty").file("b/empty", "now a file"))]
    #[case::a_file_moved_into_a_folder(base_tree().without("a.txt").file("b/d/a.txt", "a"))]
    #[case::everything_deleted(Tree::new())]
    #[case::everything_at_once(base_tree()
        .file("new.txt", "n")
        .file("a.txt", "changed")
        .without("b/c.txt")
        .without("b/d").file("b/d", "now a file")
        .without("f.txt").file("f.txt/x.txt", "x"))]
    #[tokio::test]
    async fn the_new_tree_is_written(#[case] to: Tree) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        move_to(&mut ws, &to).await?;
        assert_eq!(ws.disk_tree()?, to);
        assert!(ws.pending().await?.is_empty());
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn from_an_empty_tree() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new()).await?;
        move_to(&mut ws, &base_tree()).await?;
        assert_eq!(ws.disk_tree()?, base_tree());
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn back_and_forth() -> Result<(), anyhow::Error> {
        let to = base_tree().without("b/d").file("b/d", "now a file").without("a.txt").file("a.txt/x.txt", "x");
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        let from = ws.workspace().await?.working_parent;
        move_to(&mut ws, &to).await?;
        move_to_parent(&mut ws, from).await?;
        assert_eq!(ws.disk_tree()?, base_tree());
        assert_recorded(&mut ws).await
    }

    // Already gone is where it needs to end up anyway
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::a_file("a.txt")]
    #[case::a_folder("b")]
    #[case::a_file_made_a_folder("f.txt")]
    #[tokio::test]
    async fn a_deleted_path_already_gone_is_skipped(#[case] gone: &str) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.remove(gone)?;
        let to = match gone {
            "f.txt" => base_tree().without("f.txt").file("f.txt/x.txt", "x"),
            _ => base_tree().without(gone),
        };
        move_to(&mut ws, &to).await?;
        assert_eq!(ws.disk_tree()?, to);
        assert_recorded(&mut ws).await
    }

    // Only the topmost path of a deleted folder is deleted, so one already gone isn't looked inside
    #[tokio::test]
    async fn a_file_in_a_deleted_folder_already_gone() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.remove("b/d/e.txt")?;
        move_to(&mut ws, &base_tree().without("b")).await?;
        assert_eq!(ws.disk_tree()?, base_tree().without("b"));
        assert_recorded(&mut ws).await
    }
}

/// Which commit each side is, and what's left when one isn't there.
mod parents {
    use super::*;

    #[tokio::test]
    async fn from_a_branch_with_no_commits() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::new().await?;
        let other = ws.repo.branch("other", Parent::Branch(ws.repo.main)).await?;
        let tree = Tree::new().file("a.txt", "a").file("b/c.txt", "c");
        let commit_id = ws.repo.commit(other, &tree).await?;
        assert_eq!(ws.workspace().await?.working_parent, Parent::Branch(ws.repo.main));

        move_to_parent(&mut ws, Parent::Commit(commit_id)).await?;

        assert_eq!(ws.disk_tree()?, tree);
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn to_a_branch_with_no_commits() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::new().await?;
        let other = ws.repo.branch("other", Parent::Branch(ws.repo.main)).await?;
        let tree = Tree::new().file(".pvcsignore", "*.log\n").file("a.txt", "a").file("b/c.txt", "c");
        let commit_id = ws.repo.commit(other, &tree).await?;
        ws.reset_to(Parent::Commit(commit_id)).await?;

        let main = Parent::Branch(ws.repo.main);
        let folders = move_to_parent(&mut ws, main).await?;

        assert_eq!(ws.disk_tree()?, Tree::new());
        assert_eq!(folders, rps(&[""]));
        assert_recorded(&mut ws).await
    }

    // The branch's latest commit, which `switch` finds first, isn't looked for
    #[tokio::test]
    async fn to_a_branch_is_to_the_commit_it_was_made_from() -> Result<(), anyhow::Error> {
        let tree1 = Tree::new().file("a.txt", "a");
        let tree2 = Tree::new().file("b.txt", "b");
        let mut ws = TestWorkspace::with_tree(&tree1).await?;
        let c1 = ws.working_commit().await?.unwrap();
        let other = ws.repo.branch("other", Parent::Commit(c1)).await?;
        ws.repo.commit(other, &tree2).await?;
        let c3 = ws.repo.commit(ws.repo.main, &Tree::new().file("c.txt", "c")).await?;
        ws.reset_to(Parent::Commit(c3)).await?;

        move_to_parent(&mut ws, Parent::Branch(other)).await?;

        assert_eq!(ws.disk_tree()?, tree1);
        assert_recorded(&mut ws).await
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::from(true)]
    #[case::to(false)]
    #[tokio::test]
    async fn a_commit_not_there_changes_nothing(#[case] missing_from: bool) -> Result<(), anyhow::Error> {
        let tree = Tree::new().file("a.txt", "a").file("b/c.txt", "c");
        let ws = TestWorkspace::with_tree(&tree).await?;
        let working_parent = ws.workspace().await?.working_parent;
        let missing = Parent::Commit(CommitId::new(9999));
        let (from, to) = match missing_from {
            true => (missing, working_parent.clone()),
            false => (working_parent.clone(), missing),
        };

        let result = move_working_parent(&mut open_db(&ws.dir).await?, &mut open_workspace_db(&ws.dir).await?, TEST_WORKSPACE_ID, &from, to, &ws.dir).await;

        assert_eq!(result.unwrap_err().to_string(), "Commit CommitId(9999) not found");
        assert_eq!(ws.disk_tree()?, tree);
        assert_eq!(ws.workspace().await?.working_parent, working_parent);
        Ok(())
    }
}

/// Files that aren't committed: an ignored one in a deleted folder stays, with the folders it's in, unless something is
/// written in its place.
mod untracked {
    use super::*;

    fn base_tree() -> Tree {
        Tree::new()
            .file(".pvcsignore", "*.log\nbuild/\n")
            .file("a/x.txt", "x")
            .file("a/sub/y.txt", "y")
            .file("z.txt", "z")
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::an_ignored_file(&["a/debug.log"], &["a/debug.log"], &["a/: Add"])]
    #[case::an_ignored_file_in_a_subfolder(&["a/sub/debug.log"], &["a/sub/debug.log"], &["a/: Add", "a/sub/: Add"])]
    #[case::an_ignored_folder(&["a/build/out.o"], &["a/build/out.o"], &["a/: Add"])]
    #[case::an_ignored_folder_in_an_untracked_one(&["a/new/build/out.o"], &["a/new/build/out.o"], &["a/: Add", "a/new/: Add"])]
    #[case::ignored_files_and_others(&["a/debug.log", "a/sub/other.txt", "a/new.txt"], &["a/debug.log"], &["a/: Add"])]
    #[case::only_files_not_ignored(&["a/new.txt", "a/sub/new/other.txt"], &[], &[])]
    #[tokio::test]
    async fn in_a_deleted_folder(#[case] written: &[&str], #[case] kept: &[&str], #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        for path in written {
            ws.write(path, "untracked")?;
        }

        let to = base_tree().without("a");
        let returned = move_to(&mut ws, &to).await?;

        let expected = kept.iter().fold(to, |tree, path| tree.file(path, "untracked"));
        assert_eq!(ws.disk_tree()?, expected);
        // Given back for its rules, which may have gone with it
        assert_eq!(returned, rps(if kept.is_empty() { &[] } else { &["a"] }));
        // What it was in isn't ignored, so it's new
        assert_eq!(ws.pending().await?, pending);
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn an_ignored_file_in_a_folder_made_a_file() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write("a/debug.log", "log")?;
        ws.write("a/build/out.o", "o")?;

        let to = base_tree().without("a").file("a", "now a file");
        move_to(&mut ws, &to).await?;

        assert_eq!(ws.disk_tree()?, to);
        assert_recorded(&mut ws).await
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::a_file("a/debug.log")]
    #[case::a_file_in_an_ignored_folder("a/build/out.o")]
    #[tokio::test]
    async fn an_ignored_file_where_a_file_is_written(#[case] path: &str) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write(path, "untracked")?;

        let to = base_tree().without("a").file(path, "committed");
        move_to(&mut ws, &to).await?;

        assert_eq!(ws.disk_tree()?, to);
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn an_ignored_folder_where_a_file_is_written() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write("a/build/out.o", "o")?;
        ws.write("a/build/sub/more.o", "o")?;

        let to = base_tree().without("a").file("a/build", "committed");
        move_to(&mut ws, &to).await?;

        assert_eq!(ws.disk_tree()?, to);
        assert_recorded(&mut ws).await
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::in_a_deleted_folder("a/debug.log", "a")]
    #[case::in_a_folder_still_there("a/sub/debug.log", "a/sub")]
    #[tokio::test]
    async fn an_ignored_file_where_a_folder_is_written(#[case] path: &str, #[case] deleted: &str) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write(path, "untracked")?;

        let to = base_tree().without(deleted).file(&format!("{path}/x.txt"), "x");
        move_to(&mut ws, &to).await?;

        assert_eq!(ws.disk_tree()?, to);
        assert_recorded(&mut ws).await
    }

    // The rules are read before anything is removed or written, so it's the ones the files were ignored by that decide
    #[tokio::test]
    async fn a_folder_s_own_rules_keep_its_files_when_it_goes() -> Result<(), anyhow::Error> {
        let tree = base_tree().file("a/.pvcsignore", "*.tmp\n").file("a/sub/.pvcsignore", "*.bak\n");
        let mut ws = TestWorkspace::with_tree(&tree).await?;
        ws.write("a/cache.tmp", "tmp")?;
        ws.write("a/sub/old.bak", "bak")?;

        let returned = move_to(&mut ws, &base_tree().without("a")).await?;

        // Nothing ignores them now, so they're new
        assert_eq!(ws.disk_tree()?, base_tree().without("a").file("a/cache.tmp", "tmp").file("a/sub/old.bak", "bak"));
        assert_eq!(returned, rps(&["a"]));
        assert_eq!(ws.pending().await?, ["a/: Add", "a/cache.tmp: Add", "a/sub/: Add", "a/sub/old.bak: Add"]);
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn a_rule_the_new_tree_drops_still_keeps_a_file() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write("a/debug.log", "log")?;

        let to = base_tree().without("a").file(".pvcsignore", "build/\n");
        let returned = move_to(&mut ws, &to).await?;

        assert_eq!(ws.disk_tree()?, to.clone().file("a/debug.log", "log"));
        assert_eq!(returned, rps(&["", "a"]));
        assert_eq!(ws.pending().await?, ["a/: Add", "a/debug.log: Add"]);
        assert_recorded(&mut ws).await
    }

    // A file that isn't ignored would be a pending add, which `switch` refuses to move over once it's recorded
    #[tokio::test]
    async fn a_rule_the_new_tree_adds_doesn_t_keep_a_file() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write("a/cache.tmp", "tmp")?;

        let to = base_tree().without("a").file(".pvcsignore", "*.log\nbuild/\n*.tmp\n");
        let returned = move_to(&mut ws, &to).await?;

        assert_eq!(ws.disk_tree()?, to);
        assert_eq!(returned, rps(&[""]));
        assert_recorded(&mut ws).await
    }

    // An ignored file left by a folder that's written again is in the new folder, still ignored
    #[tokio::test]
    async fn a_folder_deleted_and_written_again() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write("a/debug.log", "log")?;
        move_to(&mut ws, &base_tree().without("a")).await?;
        // `switch` refuses to move with the folder left pending, and undoing it leaves it there for the file
        assert_eq!(ws.pending().await?, ["a/: Add"]);
        undo(ws.dir.clone()).await?;
        assert!(ws.pending().await?.is_empty());

        move_to(&mut ws, &base_tree()).await?;

        assert_eq!(ws.disk_tree()?, base_tree().file("a/debug.log", "log"));
        assert!(ws.pending().await?.is_empty());
        assert_recorded(&mut ws).await
    }
}

/// The folders given back, whose ignore rules may have changed: where a `.pvcsignore` is written or deleted, and where
/// a deleted folder left something.
mod ignore_rules_folders {
    use super::*;

    fn base_tree() -> Tree {
        Tree::new()
            .file(".pvcsignore", "*.log\n")
            .file("a/.pvcsignore", "*.tmp\n")
            .file("a/x.txt", "x")
            .file("b/y.txt", "y")
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::nothing_about_rules(base_tree().file("b/y.txt", "changed").file("c.txt", "c"), &[])]
    #[case::the_root_s_rules_changed(base_tree().file(".pvcsignore", "*.bak\n"), &[""])]
    #[case::the_root_s_rules_deleted(base_tree().without(".pvcsignore"), &[""])]
    #[case::a_folder_s_rules_changed(base_tree().file("a/.pvcsignore", "*.bak\n"), &["a"])]
    #[case::a_folder_s_rules_deleted(base_tree().without("a/.pvcsignore"), &["a"])]
    #[case::rules_added(base_tree().file("b/.pvcsignore", "*.bak\n"), &["b"])]
    #[case::rules_added_in_a_new_folder(base_tree().file("new/sub/.pvcsignore", "*.bak\n"), &["new/sub"])]
    #[case::a_folder_with_rules_deleted(base_tree().without("a"), &[])]
    #[case::a_folder_with_rules_made_a_file(base_tree().without("a").file("a", "a file"), &[])]
    #[case::rules_made_a_folder(base_tree().without("a/.pvcsignore").file("a/.pvcsignore/x.txt", "x"), &["a"])]
    #[case::several(base_tree().without(".pvcsignore").file("a/.pvcsignore", "*.bak\n").file("b/.pvcsignore", "*.bak\n"), &["", "a", "b"])]
    #[tokio::test]
    async fn given_back(#[case] to: Tree, #[case] folders: &[&str]) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        let returned = move_to(&mut ws, &to).await?;
        assert_eq!(ws.disk_tree()?, to);
        assert_eq!(returned, rps(folders));
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn a_deleted_folder_that_left_something() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write("a/cache.tmp", "tmp")?;
        ws.write("b/sub/debug.log", "log")?;

        let returned = move_to(&mut ws, &Tree::new().file("c.txt", "c")).await?;

        assert_eq!(returned, rps(&["", "a", "b"]));
        assert_eq!(ws.disk_tree()?, Tree::new().file("c.txt", "c").file("a/cache.tmp", "tmp").file("b/sub/debug.log", "log"));
        assert_eq!(ws.pending().await?, ["a/: Add", "a/cache.tmp: Add", "b/: Add", "b/sub/: Add", "b/sub/debug.log: Add"]);
        assert_recorded(&mut ws).await
    }
}

/// Committed files and folders an ignore rule matches, from a rule added after they were committed. Ignoring never
/// applies to what's tracked, so a deleted folder takes them with it, as git does.
mod tracked_and_ignored {
    use super::*;

    fn base_tree() -> Tree {
        Tree::new()
            .file(".pvcsignore", "*.log\nbuild/\n")
            .file("a/x.txt", "x")
            .file("a/debug.log", "committed")
            .file("a/build/out.o", "committed")
            .file("a/sub/build/deep/out.o", "committed")
            .file("build/out.o", "committed")
            .file("z.txt", "z")
    }

    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::a_folder_holding_them(base_tree().without("a"))]
    #[case::an_ignored_folder(base_tree().without("build"))]
    #[case::a_folder_holding_them_made_a_file(base_tree().without("a").file("a", "a file"))]
    #[case::an_ignored_folder_made_a_file(base_tree().without("build").file("build", "a file"))]
    #[case::everything(Tree::new())]
    #[tokio::test]
    async fn are_deleted_with_their_folder(#[case] to: Tree) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        move_to(&mut ws, &to).await?;
        assert_eq!(ws.disk_tree()?, to);
        assert_recorded(&mut ws).await
    }

    // What isn't tracked there is still kept
    #[tokio::test]
    async fn untracked_ignored_files_beside_them_stay() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&base_tree()).await?;
        ws.write("a/other.log", "untracked")?;
        ws.write("a/build/other.o", "untracked")?;
        ws.write("build/other.o", "untracked")?;
        ws.write("a/sub/build/deep/other.o", "untracked")?;

        let to = Tree::new().file(".pvcsignore", "*.log\nbuild/\n");
        move_to(&mut ws, &to).await?;

        let expected = to
            .file("a/other.log", "untracked")
            .file("a/build/other.o", "untracked")
            .file("build/other.o", "untracked")
            .file("a/sub/build/deep/other.o", "untracked");
        assert_eq!(ws.disk_tree()?, expected);
        assert_recorded(&mut ws).await
    }

    #[tokio::test]
    async fn an_empty_committed_folder_ignored() -> Result<(), anyhow::Error> {
        let tree = Tree::new().file(".pvcsignore", "build/\n").dir("a/build").file("a/x.txt", "x");
        let mut ws = TestWorkspace::with_tree(&tree).await?;
        let to = Tree::new().file(".pvcsignore", "build/\n");
        move_to(&mut ws, &to).await?;
        assert_eq!(ws.disk_tree()?, to);
        assert_recorded(&mut ws).await
    }
}

