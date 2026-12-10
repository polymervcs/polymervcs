//! `refresh_ignored`, which brings the pending changes under a folder back in line with the ignore rules after they
//! may have changed there (a `.pvcsignore` written, edited or deleted, or a folder renamed): what's newly ignored and
//! untracked is no longer pending, and what's no longer ignored is added. Ignoring only keeps out what isn't tracked, so
//! the pending changes of tracked files stay. The GUI's watcher calls it after recording the change to the
//! `.pvcsignore` itself, as `write_rules` and `delete_rules` do here.

use common::{
    testing::{TestWorkspace, Tree},
    workspace::op::{
        addfile::add_file,
        changefile::change_file,
        deletefile::delete_file,
        pending::{refresh_pending, update_pending_file_to_be_committed},
        refreshignored::{ignore_rules_folder, refresh_ignored},
        renamefile::rename_file,
    },
};

use crate::addchangedelete::as_refreshed;

fn tree() -> Tree {
    Tree::new()
        .file(".pvcsignore", "*.log\nbuild/\n")
        .file("a/e.txt", "e")
        .file("a/sub/s.txt", "s")
        .file("a/tracked.log", "log")
        .file("ab/f.txt", "f")
        .file("top.txt", "t")
}

async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    add_file(&ws.dir, &ws.path(path), path.to_string()).await
}

async fn refreshed(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    refresh_pending(&ws.dir).await?;
    ws.pending().await
}

/// Writes the `.pvcsignore` in `folder` ("" for the root) and follows it as the GUI's watcher does: records the change
/// to the file, then refreshes what's ignored in its folder
async fn write_rules(ws: &TestWorkspace, folder: &str, rules: &str) -> Result<Vec<String>, anyhow::Error> {
    let path = match folder {
        "" => ".pvcsignore".to_string(),
        _ => format!("{folder}/.pvcsignore"),
    };
    ws.write(&path, rules)?;
    add(ws, &path).await?;
    refresh_ignored(&ws.dir, &ignore_rules_folder(&path).unwrap()).await?;
    ws.pending().await
}

/// Deletes the root's `.pvcsignore` and follows it as the GUI's watcher does
async fn delete_rules(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    ws.remove(".pvcsignore")?;
    delete_file(&ws.dir, &ws.path(".pvcsignore")).await?;
    refresh_ignored(&ws.dir, "").await?;
    ws.pending().await
}

#[tokio::test]
async fn nothing_changed_changes_nothing() -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("new.txt", "new")?;
    ws.write("x.log", "x")?;
    assert_eq!(refreshed(&ws).await?, ["new.txt: Add"]);
    refresh_ignored(&ws.dir, "").await?;
    refresh_ignored(&ws.dir, "a").await?;
    assert_eq!(ws.pending().await?, ["new.txt: Add"]);
    Ok(())
}

mod newly_ignored {
    use super::*;

    #[tokio::test]
    async fn what_a_new_rule_ignores_is_no_longer_pending() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        for path in ["x.tmp", "a/y.tmp", "a/sub/z.tmp", "tmp/w.txt", "tmp/sub/v.txt", "new.txt", "a/new.txt"] {
            ws.write(path, "new")?;
        }
        assert_eq!(refreshed(&ws).await?.len(), 9);

        let expected = [".pvcsignore: Changed", "a/new.txt: Add", "new.txt: Add"];
        assert_eq!(write_rules(&ws, "", "*.log\nbuild/\n*.tmp\ntmp/\n").await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_s_rules_only_apply_under_it() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        for path in ["x.tmp", "a/y.tmp", "a/sub/z.tmp", "ab/y.tmp"] {
            ws.write(path, "new")?;
        }
        refresh_pending(&ws.dir).await?;

        let expected = ["a/.pvcsignore: Add", "ab/y.tmp: Add", "x.tmp: Add"];
        assert_eq!(write_rules(&ws, "a", "*.tmp\n").await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    // The root's rules ignore all three, but only what's under `a` is looked at (not `ab`, whose name starts the same)
    #[tokio::test]
    async fn only_what_is_under_the_folder_is_refreshed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        for path in ["x.tmp", "a/y.tmp", "ab/y.tmp"] {
            ws.write(path, "new")?;
        }
        refresh_pending(&ws.dir).await?;

        ws.write(".pvcsignore", "*.tmp\n")?;
        refresh_ignored(&ws.dir, "a").await?;
        assert_eq!(ws.pending().await?, ["ab/y.tmp: Add", "x.tmp: Add"]);
        Ok(())
    }

    // Ignoring only keeps out what isn't tracked, so the pending changes of what's committed stay, even in a folder
    // that's ignored now
    #[tokio::test]
    async fn the_pending_changes_of_tracked_files_stay() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree().file("c.tmp", "c")).await?;
        ws.write("c.tmp", "changed")?;
        change_file(&ws.dir, &ws.path("c.tmp")).await?;
        ws.write("a/sub/s.txt", "changed")?;
        change_file(&ws.dir, &ws.path("a/sub/s.txt")).await?;
        ws.remove("top.txt")?;
        delete_file(&ws.dir, &ws.path("top.txt")).await?;
        ws.rename("a/e.txt", "a/e.tmp")?;
        rename_file(&ws.dir, &"a/e.txt".to_string(), "a/e.tmp".to_string()).await?;
        ws.write("a/new.md", "new")?;
        add(&ws, "a/new.md").await?;
        ws.write("x.tmp", "new")?;
        add(&ws, "x.tmp").await?;
        assert_eq!(ws.pending().await?, [
            "a/e.tmp: Renamed from a/e.txt",
            "a/new.md: Add",
            "a/sub/s.txt: Changed",
            "c.tmp: Changed",
            "top.txt: Delete",
            "x.tmp: Add",
        ]);

        assert_eq!(write_rules(&ws, "", "*.tmp\n*.txt\na/\n").await?, [
            ".pvcsignore: Changed",
            "a/e.tmp: Renamed from a/e.txt",
            "a/sub/s.txt: Changed",
            "c.tmp: Changed",
            "top.txt: Delete",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn what_stays_keeps_whether_it_is_to_be_committed() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new.txt", "new")?;
        ws.write("x.tmp", "new")?;
        refresh_pending(&ws.dir).await?;
        update_pending_file_to_be_committed(&ws.dir, false, "new.txt".to_string()).await?;

        assert_eq!(write_rules(&ws, "", "*.tmp\n").await?, [".pvcsignore: Changed", "new.txt: Add (not to be committed)"]);
        Ok(())
    }

    // As in git, a rule starting with `!` takes back what an earlier one ignored, but not under an ignored folder
    #[tokio::test]
    async fn a_negated_rule_keeps_what_it_names() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        for path in ["x.tmp", "keep.tmp", "tmp/keep.txt", "tmp/other.txt"] {
            ws.write(path, "new")?;
        }
        refresh_pending(&ws.dir).await?;

        let expected = [".pvcsignore: Changed", "keep.tmp: Add"];
        assert_eq!(write_rules(&ws, "", "*.tmp\n!keep.tmp\ntmp/\n!tmp/keep.txt\n").await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }
}

mod newly_not_ignored {
    use super::*;

    fn untracked(ws: &TestWorkspace) -> Result<(), anyhow::Error> {
        for path in ["x.log", "a/y.log", "a/sub/z.log", "build/out.bin", "build/sub/o.bin", "build/z.log"] {
            ws.write(path, "new")?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn what_a_rule_no_longer_ignores_is_added() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        untracked(&ws)?;
        assert!(refreshed(&ws).await?.is_empty());

        let expected = [".pvcsignore: Changed", "build/: Add", "build/out.bin: Add", "build/sub/: Add", "build/sub/o.bin: Add"];
        assert_eq!(write_rules(&ws, "", "*.log\n").await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn what_a_deleted_pvcsignore_ignored_is_added() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        untracked(&ws)?;
        refresh_pending(&ws.dir).await?;

        let expected = [
            ".pvcsignore: Delete",
            "a/sub/z.log: Add",
            "a/y.log: Add",
            "build/: Add",
            "build/out.bin: Add",
            "build/sub/: Add",
            "build/sub/o.bin: Add",
            "build/z.log: Add",
            "x.log: Add",
        ];
        assert_eq!(delete_rules(&ws).await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    // A deeper .pvcsignore's rules take precedence over the root's, under its folder only
    #[tokio::test]
    async fn a_deeper_rule_takes_back_what_the_root_s_ignored() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        untracked(&ws)?;
        refresh_pending(&ws.dir).await?;

        let expected = ["a/.pvcsignore: Add", "a/sub/z.log: Add", "a/y.log: Add"];
        assert_eq!(write_rules(&ws, "a", "!*.log\n").await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn what_is_in_an_added_folder_is_added() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("new/x.log", "new")?;
        ws.write("new/deeper/y.log", "new")?;
        add(&ws, "new").await?;
        assert_eq!(ws.pending().await?, ["new/: Add", "new/deeper/: Add"]);

        assert_eq!(write_rules(&ws, "", "").await?, [
            ".pvcsignore: Changed",
            "new/: Add",
            "new/deeper/: Add",
            "new/deeper/y.log: Add",
            "new/x.log: Add",
        ]);
        Ok(())
    }

    // What's committed in a renamed folder is found under the folder's committed name, so it isn't added
    #[tokio::test]
    async fn what_is_in_a_renamed_folder_is_added() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.rename("a", "a2")?;
        rename_file(&ws.dir, &"a".to_string(), "a2".to_string()).await?;
        ws.write("a2/y.log", "new")?;
        ws.write("a2/sub/z.log", "new")?;
        assert_eq!(ws.pending().await?, ["a2/: Renamed from a/"]);

        assert_eq!(write_rules(&ws, "", "").await?, [
            ".pvcsignore: Changed",
            "a2/: Renamed from a/",
            "a2/sub/z.log: Add",
            "a2/y.log: Add",
        ]);
        Ok(())
    }

    // Nothing under an ignored folder can be taken back, so a .pvcsignore in one changes nothing
    #[tokio::test]
    async fn rules_in_an_ignored_folder_change_nothing() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        untracked(&ws)?;
        refresh_pending(&ws.dir).await?;

        assert!(write_rules(&ws, "build", "!*\n").await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn on_a_branch_with_no_commits() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::new().await?;
        ws.write(".pvcsignore", "*.tmp\n")?;
        ws.write("x.tmp", "x")?;
        ws.write("a/y.tmp", "y")?;
        ws.write("z.txt", "z")?;
        assert_eq!(refreshed(&ws).await?, [".pvcsignore: Add", "a/: Add", "z.txt: Add"]);

        let expected = [".pvcsignore: Add", "a/: Add", "a/y.tmp: Add", "x.tmp: Add", "z.txt: Add"];
        assert_eq!(write_rules(&ws, "", "").await?, expected);
        assert_eq!(as_refreshed(&mut ws).await?, expected);
        Ok(())
    }
}

/// A pending folder whose name is ignored: one that's tracked stays pending, and what's untracked in it stays out, as
/// `add_file` and `refresh_pending` leave it
mod pending_folders_that_are_ignored {
    use super::*;

    #[tokio::test]
    async fn what_is_in_a_folder_made_from_a_file_stays_out() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree().file("build", "a file")).await?;
        ws.remove("build")?;
        ws.write("build/out.bin", "out")?;
        add(&ws, "build").await?;
        assert_eq!(ws.pending().await?, ["build/: Changed"]);

        refresh_ignored(&ws.dir, "").await?;
        assert_eq!(ws.pending().await?, ["build/: Changed"]);
        assert_eq!(as_refreshed(&mut ws).await?, ["build/: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn what_is_in_a_renamed_folder_whose_new_name_is_ignored_now_is_dropped() -> Result<(), anyhow::Error> {
        let ws = TestWorkspace::with_tree(&tree()).await?;
        ws.rename("a", "out")?;
        rename_file(&ws.dir, &"a".to_string(), "out".to_string()).await?;
        ws.write("out/new.txt", "new")?;
        add(&ws, "out/new.txt").await?;
        assert_eq!(ws.pending().await?, ["out/: Renamed from a/", "out/new.txt: Add"]);

        assert_eq!(write_rules(&ws, "", "*.log\nout/\n").await?, [".pvcsignore: Changed", "out/: Renamed from a/"]);
        // As adding it says
        ws.write("out/other.txt", "new")?;
        add(&ws, "out/other.txt").await?;
        assert_eq!(ws.pending().await?, [".pvcsignore: Changed", "out/: Renamed from a/"]);
        Ok(())
    }
}

#[rustfmt::skip]
#[rstest::rstest]
#[case::gone("gone")]
#[case::a_file("top.txt")]
#[tokio::test]
async fn a_folder_that_is_not_there_changes_nothing(#[case] folder: &str) -> Result<(), anyhow::Error> {
    let ws = TestWorkspace::with_tree(&tree()).await?;
    ws.write("new.txt", "new")?;
    refresh_pending(&ws.dir).await?;
    refresh_ignored(&ws.dir, folder).await?;
    assert_eq!(ws.pending().await?, ["new.txt: Add"]);
    Ok(())
}
