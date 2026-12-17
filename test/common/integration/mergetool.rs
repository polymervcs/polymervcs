//! `run_merge_tool`, which opens the merge tool set in the local config on the three sides of a conflict and gives
//! back what it saved, and `resolve_conflict_with_merge_tool_output`, which resolves the conflict as `Merged` with it:
//! it writes the result to disk and adds it to the merge's merged files, keeping a local change to the file (in the
//! merged file's `pre_merge`) in place of its pending change, as `resolve_conflicts` does.
//!
//! The merge tool is a `FakeTool` set in a `TestHome`'s config, mostly `join`ing the three sides it's given into its
//! result, so the result shows what it was given. Each merge starts from `TestWorkspace::merging`, which skips the
//! server, with every blob already cached.

use common::{
    client::merge::{KeepSide, MergeToolOutput, apply_merge, cancel_merge, resolve_conflict_with_merge_tool_output, resolve_conflicts, run_merge_tool, unresolve_conflict},
    db::{file::{FileEntry, FileId}, op::merge::ConflictResolution},
    localconfig::{localconfig::LocalConfig, mergetool::MergeTool},
    testing::{FakeTool, TestHome, TestWorkspace, Tree, rp},
    workspace::{
        activemerge::ActiveMerge,
        manytomany::pendingfile::PendingFileType,
        mergedfile::{MergedFile, MergedFileType},
        op::{changefile::change_file, deletefile::delete_file, pending::refresh_pending, renamefile::rename_file},
    },
};

/// The fake tool's command that joins the workspace's, the ancestor's and the incoming side, in that order.
const JOIN: &str = "join \"$WORKSPACE\" \"$ANCESTOR\" \"$INCOMING\" \"$MERGED\"";

/// What `JOIN` saves for a conflict between the workspace's and the incoming commit's files.
const JOINED: &str = "workspace\nancestor\nincoming\n";

/// Files and folders at three depths, each conflicted file's content a line, so the sides join into lines.
fn base_tree() -> Tree {
    Tree::new()
        .file("a.txt", "ancestor\n")
        .file("b/c.txt", "ancestor\n")
        .file("b/d/e.txt", "e")
        .file("f.txt", "f")
}

/// The workspace's commit: both `a.txt` and `b/c.txt` changed, and a file only it added.
fn workspace_tree() -> Tree {
    base_tree().file("a.txt", "workspace\n").file("b/c.txt", "workspace\n").file("w.txt", "w")
}

/// The incoming commit: `a.txt` and `b/c.txt` changed differently, so both conflict, and a clean add.
fn incoming_tree() -> Tree {
    base_tree().file("a.txt", "incoming\n").file("b/c.txt", "incoming\n").file("n.txt", "n")
}

/// A workspace being merged, with the fake tool set as its merge tool in a `TestHome`.
struct Merging {
    home: TestHome,
    tool: FakeTool,
    ws: TestWorkspace,
}

impl Merging {
    /// A workspace merging the incoming tree, with conflicts at `a.txt` and `b/c.txt` and nothing resolved, and `JOIN`
    /// as its merge tool.
    async fn new() -> Result<Merging, anyhow::Error> {
        Merging::of(&base_tree(), &workspace_tree(), &incoming_tree()).await
    }

    async fn of(ancestor: &Tree, workspace: &Tree, incoming: &Tree) -> Result<Merging, anyhow::Error> {
        let home = TestHome::install()?;
        let tool = FakeTool::new().await?;
        let (ws, _) = TestWorkspace::merging(ancestor, workspace, incoming).await?;
        let merging = Merging { home, tool, ws };
        merging.set_tool(JOIN)?;
        Ok(merging)
    }

    /// Sets the fake tool given `args` as the merge tool.
    fn set_tool(&self, args: &str) -> Result<(), anyhow::Error> {
        self.set_merge_tool(self.tool.merge_tool(args))
    }

    fn set_merge_tool(&self, merge_tool: MergeTool) -> Result<(), anyhow::Error> {
        self.home.write_config(&LocalConfig { merge_tool: Some(merge_tool), ..LocalConfig::default() })
    }

    async fn run(&self, path: &str) -> Result<MergeToolOutput, anyhow::Error> {
        let _running = self.tool.running().await;
        run_merge_tool(&self.ws.dir, &rp(path)).await
    }

    /// Runs the merge tool on `path` and resolves its conflict with the result.
    async fn resolve(&self, path: &str) -> Result<(), anyhow::Error> {
        let output = self.run(path).await?;
        resolve_conflict_with_merge_tool_output(&self.ws.dir, &output).await
    }

    async fn run_error(&self, path: &str) -> String {
        match self.run(path).await {
            Ok(_) => panic!("The merge tool was run on {path}, not refused"),
            Err(err) => err.to_string(),
        }
    }

    async fn resolve_error(&self, output: &MergeToolOutput) -> String {
        match resolve_conflict_with_merge_tool_output(&self.ws.dir, output).await {
            Ok(()) => panic!("The merge tool's result was used, not refused"),
            Err(err) => err.to_string(),
        }
    }

    /// Checks the fake tool never ran. Only outside Windows does it record that it did.
    fn assert_tool_not_run(&self) -> Result<(), anyhow::Error> {
        #[cfg(not(windows))]
        assert_eq!(self.tool.arguments()?, None, "The merge tool was run");
        Ok(())
    }
}

/// The merge's conflicts, sorted by path, each as its path and its resolution (`unresolved` for none).
async fn resolutions(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    let Some(ActiveMerge::ResolvingMerge { conflicts, .. }) = ws.active_merge().await? else {
        panic!("The merge isn't being resolved: {:?}", ws.active_merge().await?);
    };
    let mut lines = conflicts.iter()
        .map(|conflict| match conflict.resolution {
            Some(resolution) => format!("{}: {resolution:?}", conflict.path),
            None => format!("{}: unresolved", conflict.path),
        })
        .collect::<Vec<_>>();
    lines.sort();
    Ok(lines)
}

/// The merged file at `path`.
async fn merged_file(ws: &TestWorkspace, path: &str) -> Result<MergedFile, anyhow::Error> {
    let active_merge = ws.active_merge().await?.expect("No merge");
    Ok(active_merge.merged_files().iter().find(|merged_file| merged_file.path == rp(path)).cloned().expect("Not merged"))
}

/// The `FileId` the workspace's commit has at `path`.
async fn workspace_file_id(ws: &mut TestWorkspace, path: &str) -> Result<FileId, anyhow::Error> {
    let commit = ws.working_commit().await?.expect("No commit");
    Ok(ws.repo.file_ids(commit).await?[path])
}

/// Checks that `refresh_pending` finds the disk as the pending changes and merged files describe it, so leaves both as
/// they are, and that the oracle agrees.
async fn assert_refresh_changes_nothing(ws: &mut TestWorkspace) -> Result<(), anyhow::Error> {
    let (pending, merged) = (ws.pending().await?, ws.merged().await?);
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
    assert_eq!(ws.merged().await?, merged, "refresh_pending changed the merged files");
    ws.check_disk().await
}

/// Checks that an operation was refused, leaving the disk, the pending changes and the merge as they were before it.
struct Unchanged {
    disk: Tree,
    pending: Vec<String>,
    active_merge: Option<ActiveMerge>,
}

impl Unchanged {
    async fn before(ws: &TestWorkspace) -> Result<Self, anyhow::Error> {
        Ok(Self { disk: ws.disk_tree()?, pending: ws.pending().await?, active_merge: ws.active_merge().await? })
    }

    async fn check(self, ws: &TestWorkspace) -> Result<(), anyhow::Error> {
        assert_eq!(ws.disk_tree()?, self.disk);
        assert_eq!(ws.pending().await?, self.pending);
        assert_eq!(ws.active_merge().await?, self.active_merge);
        Ok(())
    }
}

mod resolved {
    use super::*;

    #[tokio::test]
    async fn the_tools_result_is_written_and_merged() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        // The tool only writes temporary files, so nothing has changed until its result is used
        assert_eq!(m.ws.disk_tree()?, workspace_tree());
        assert_eq!(resolutions(&m.ws).await?, ["a.txt: unresolved", "b/c.txt: unresolved"]);
        resolve_conflict_with_merge_tool_output(&m.ws.dir, &output).await?;

        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", JOINED));
        assert!(m.ws.pending().await?.is_empty());
        assert_eq!(resolutions(&m.ws).await?, ["a.txt: Merged", "b/c.txt: unresolved"]);
        assert_eq!(m.ws.merged().await?, ["a.txt: Changed (Merged)"]);
        let merged = merged_file(&m.ws, "a.txt").await?;
        let workspace_id = workspace_file_id(&mut m.ws, "a.txt").await?;
        assert!(matches!(merged.merged_file_type, MergedFileType::Changed { changed_file_id, entry: FileEntry::File(_) } if changed_file_id == workspace_id));
        assert_eq!(merged.resolution, Some(ConflictResolution::Merged));
        assert_eq!(merged.pre_merge, None);
        // Which also checks that the entry is the file on disk
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    #[tokio::test]
    async fn a_file_in_a_folder() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.resolve("b/c.txt").await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("b/c.txt", JOINED));
        assert_eq!(m.ws.merged().await?, ["b/c.txt: Changed (Merged)"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    // So the tool can tell the file's type from its extension
    #[cfg(not(windows))]
    #[tokio::test]
    async fn each_side_is_a_file_of_the_conflicts_name_in_a_folder_of_its_own() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("b/c.txt").await?;
        let arguments = m.tool.arguments()?.expect("The merge tool wasn't run");
        let files = arguments[1..].iter().map(std::path::PathBuf::from).collect::<Vec<_>>();
        let temp_dir = files[0].parent().unwrap().parent().unwrap().to_path_buf();
        assert!(temp_dir.file_name().unwrap().to_str().unwrap().starts_with("pvcs-merge-"));
        assert_eq!(files, ["workspace", "ancestor", "incoming", "merged"].map(|side| temp_dir.join(side).join("c.txt")));
        assert!(!temp_dir.starts_with(&m.ws.dir));

        // They're removed once the output is dropped, used or not
        drop(output);
        assert!(!temp_dir.exists());
        Ok(())
    }

    #[tokio::test]
    async fn a_file_both_sides_added_has_an_empty_ancestor() -> Result<(), anyhow::Error> {
        let mut m = Merging::of(&base_tree(), &base_tree().file("n.txt", "workspace\n"), &base_tree().file("n.txt", "incoming\n")).await?;
        assert_eq!(resolutions(&m.ws).await?, ["n.txt: unresolved"]);
        m.resolve("n.txt").await?;
        assert_eq!(m.ws.disk_tree()?, base_tree().file("n.txt", "workspace\nincoming\n"));
        assert_eq!(m.ws.merged().await?, ["n.txt: Changed (Merged)"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    #[tokio::test]
    async fn beside_the_other_resolutions() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        resolve_conflicts(&m.ws.dir, &[rp("b/c.txt")], KeepSide::Incoming).await?;
        m.resolve("a.txt").await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", JOINED).file("b/c.txt", "incoming\n"));
        assert_eq!(m.ws.merged().await?, ["a.txt: Changed (Merged)", "b/c.txt: Changed (KeepIncoming)"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    #[tokio::test]
    async fn and_the_merge_is_applied_with_it() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.resolve("a.txt").await?;
        resolve_conflicts(&m.ws.dir, &[rp("b/c.txt")], KeepSide::Workspace).await?;
        apply_merge(&m.ws.dir).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", JOINED).file("n.txt", "n"));
        assert_eq!(m.ws.merged().await?, ["a.txt: Changed (Merged)", "b/c.txt: Changed (KeepWorkspace)", "n.txt: Add"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    #[tokio::test]
    async fn then_unresolved_and_resolved_again_another_way() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.resolve("a.txt").await?;
        unresolve_conflict(&m.ws.dir, &rp("a.txt")).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree());
        assert!(m.ws.pending().await?.is_empty());
        assert_eq!(resolutions(&m.ws).await?, ["a.txt: unresolved", "b/c.txt: unresolved"]);
        assert!(m.ws.merged().await?.is_empty());
        assert_refresh_changes_nothing(&mut m.ws).await?;

        resolve_conflicts(&m.ws.dir, &[rp("a.txt")], KeepSide::Incoming).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", "incoming\n"));
        assert_eq!(m.ws.merged().await?, ["a.txt: Changed (KeepIncoming)"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    #[tokio::test]
    async fn then_cancelled_with_the_merge() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.resolve("a.txt").await?;
        cancel_merge(&m.ws.dir).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree());
        assert!(m.ws.pending().await?.is_empty());
        assert_eq!(m.ws.active_merge().await?, None);
        Ok(())
    }
}

/// A local change to the conflicted file is kept in the merged file's `pre_merge`, in place of its pending change.
mod over_a_local_change {
    use super::*;

    #[tokio::test]
    async fn a_local_edit_is_the_workspaces_side() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.ws.write("a.txt", "local\n")?;
        change_file(&m.ws.dir, &m.ws.path("a.txt")).await?;
        m.resolve("a.txt").await?;

        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", "local\nancestor\nincoming\n"));
        assert!(m.ws.pending().await?.is_empty());
        assert_eq!(m.ws.merged().await?, ["a.txt: Changed (Merged)"]);
        let merged = merged_file(&m.ws, "a.txt").await?;
        let pre_merge = merged.pre_merge.expect("The local edit wasn't kept");
        assert_eq!(pre_merge.pending_file_type, PendingFileType::Changed { changed_file_id: workspace_file_id(&mut m.ws, "a.txt").await? });
        assert!(!pre_merge.is_dir);
        assert!(pre_merge.to_be_committed);
        assert!(matches!(pre_merge.entry, Some(FileEntry::File(_))));
        assert_ne!(pre_merge.entry.as_ref(), merged.merged_file_type.entry());
        assert_refresh_changes_nothing(&mut m.ws).await?;

        // Unresolving puts the edit back
        unresolve_conflict(&m.ws.dir, &rp("a.txt")).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", "local\n"));
        assert_eq!(m.ws.pending().await?, ["a.txt: Changed"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    // With nothing pending, the merged file has no local change to put back
    #[tokio::test]
    async fn a_local_edit_not_yet_recorded_is_the_workspaces_side() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.ws.write("a.txt", "local\n")?;
        m.resolve("a.txt").await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", "local\nancestor\nincoming\n"));
        assert_eq!(merged_file(&m.ws, "a.txt").await?.pre_merge, None);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    // The tool can't be given nothing as a side, so a local delete gives it the workspace's committed file
    #[tokio::test]
    async fn a_local_delete_gives_the_workspaces_committed_file() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.ws.remove("a.txt")?;
        delete_file(&m.ws.dir, &m.ws.path("a.txt")).await?;
        assert_eq!(m.ws.pending().await?, ["a.txt: Delete"]);
        m.resolve("a.txt").await?;

        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", JOINED));
        assert!(m.ws.pending().await?.is_empty());
        assert_eq!(m.ws.merged().await?, ["a.txt: Changed (Merged)"]);
        let pre_merge = merged_file(&m.ws, "a.txt").await?.pre_merge.expect("The local delete wasn't kept");
        assert_eq!(pre_merge.pending_file_type, PendingFileType::Delete { delete_file_id: workspace_file_id(&mut m.ws, "a.txt").await? });
        assert_eq!(pre_merge.entry, None);
        assert_refresh_changes_nothing(&mut m.ws).await?;

        unresolve_conflict(&m.ws.dir, &rp("a.txt")).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().without("a.txt"));
        assert_eq!(m.ws.pending().await?, ["a.txt: Delete"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    #[tokio::test]
    async fn an_empty_folder_made_locally_is_replaced() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.ws.remove("a.txt")?;
        m.ws.mkdir("a.txt")?;
        refresh_pending(&m.ws.dir).await?;
        assert_eq!(m.ws.pending().await?, ["a.txt/: Changed"]);
        m.resolve("a.txt").await?;

        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", JOINED));
        assert!(m.ws.pending().await?.is_empty());
        assert_eq!(m.ws.merged().await?, ["a.txt: Changed (Merged)"]);
        let pre_merge = merged_file(&m.ws, "a.txt").await?.pre_merge.expect("The local folder wasn't kept");
        assert!(pre_merge.is_dir);
        assert_eq!(pre_merge.entry, Some(FileEntry::Directory));
        assert_refresh_changes_nothing(&mut m.ws).await?;

        unresolve_conflict(&m.ws.dir, &rp("a.txt")).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().without("a.txt").dir("a.txt"));
        assert_eq!(m.ws.pending().await?, ["a.txt/: Changed"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    // The workspace can keep changing while the tool is open. Its result replaces an edit made meanwhile, which is kept
    // to be put back as any local edit is.
    #[tokio::test]
    async fn an_edit_made_while_the_tool_was_open_is_replaced() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        m.ws.write("a.txt", "local\n")?;
        change_file(&m.ws.dir, &m.ws.path("a.txt")).await?;
        resolve_conflict_with_merge_tool_output(&m.ws.dir, &output).await?;

        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", JOINED));
        assert!(m.ws.pending().await?.is_empty());
        let pre_merge = merged_file(&m.ws, "a.txt").await?.pre_merge.expect("The local edit wasn't kept");
        assert!(matches!(pre_merge.pending_file_type, PendingFileType::Changed { .. }));
        assert_refresh_changes_nothing(&mut m.ws).await?;

        unresolve_conflict(&m.ws.dir, &rp("a.txt")).await?;
        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", "local\n"));
        assert_eq!(m.ws.pending().await?, ["a.txt: Changed"]);
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_folder_made_while_the_tool_was_open_is_replaced() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        m.ws.remove("a.txt")?;
        m.ws.mkdir("a.txt")?;
        refresh_pending(&m.ws.dir).await?;
        resolve_conflict_with_merge_tool_output(&m.ws.dir, &output).await?;

        assert_eq!(m.ws.disk_tree()?, workspace_tree().file("a.txt", JOINED));
        assert!(m.ws.pending().await?.is_empty());
        assert!(merged_file(&m.ws, "a.txt").await?.pre_merge.expect("The local folder wasn't kept").is_dir);
        assert_refresh_changes_nothing(&mut m.ws).await
    }

    #[tokio::test]
    async fn pending_changes_elsewhere_are_kept() -> Result<(), anyhow::Error> {
        let mut m = Merging::new().await?;
        m.ws.write("b/c.txt", "local\n")?;
        m.ws.write("f.txt", "local")?;
        m.ws.write("b/new.txt", "new")?;
        refresh_pending(&m.ws.dir).await?;
        assert_eq!(m.ws.pending().await?, ["b/c.txt: Changed", "b/new.txt: Add", "f.txt: Changed"]);
        m.resolve("a.txt").await?;
        assert_eq!(
            m.ws.disk_tree()?,
            workspace_tree().file("a.txt", JOINED).file("b/c.txt", "local\n").file("f.txt", "local").file("b/new.txt", "new"),
        );
        assert_eq!(m.ws.pending().await?, ["b/c.txt: Changed", "b/new.txt: Add", "f.txt: Changed"]);
        assert_refresh_changes_nothing(&mut m.ws).await
    }
}

/// `run_merge_tool` refusing before the tool is opened, so nobody merges for nothing, leaving the disk, the pending
/// changes and the merge as they were.
mod run_refused {
    use super::*;

    async fn assert_refused(m: &Merging, path: &str, message: &str) -> Result<(), anyhow::Error> {
        let unchanged = Unchanged::before(&m.ws).await?;
        assert_eq!(m.run_error(path).await, message);
        m.assert_tool_not_run()?;
        unchanged.check(&m.ws).await
    }

    #[tokio::test]
    async fn once_the_merge_has_been_applied() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        resolve_conflicts(&m.ws.dir, &[rp("a.txt"), rp("b/c.txt")], KeepSide::Workspace).await?;
        apply_merge(&m.ws.dir).await?;
        assert_refused(&m, "a.txt", "Merge has already been applied").await
    }

    #[tokio::test]
    async fn for_a_path_with_no_conflict() -> Result<(), anyhow::Error> {
        // A clean file, a file neither side changed, one that isn't there, and a folder
        let m = Merging::new().await?;
        for path in ["n.txt", "f.txt", "nope.txt", "b"] {
            assert_refused(&m, path, &format!("No conflict found for {path}")).await?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn for_a_name_the_workspace_has_in_another_case() -> Result<(), anyhow::Error> {
        // Only one of the two names can be kept, so there's nothing to merge
        let m = Merging::of(&base_tree(), &base_tree().file("N.txt", "workspace\n"), &incoming_tree()).await?;
        assert_refused(&m, "n.txt", "n.txt and N.txt can't both be kept, as some systems read them as one name, so keep one side").await
    }

    #[tokio::test]
    async fn when_already_resolved() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        resolve_conflicts(&m.ws.dir, &[rp("a.txt")], KeepSide::Incoming).await?;
        m.resolve("b/c.txt").await?;
        let m = Merging { tool: FakeTool::new().await?, ..m };
        m.set_tool(JOIN)?;
        for path in ["a.txt", "b/c.txt"] {
            assert_refused(&m, path, &format!("{path} has already been resolved, so undo its resolution first")).await?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn in_a_folder_deleted_locally() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.ws.remove("b")?;
        delete_file(&m.ws.dir, &m.ws.path("b")).await?;
        assert_refused(&m, "b/c.txt", "b has been deleted or renamed, so undo that before resolving b/c.txt").await
    }

    #[tokio::test]
    async fn in_a_folder_renamed_locally() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.ws.rename("b", "b2")?;
        rename_file(&m.ws.dir, &rp("b"), rp("b2")).await?;
        assert_refused(&m, "b/c.txt", "b has been deleted or renamed, so undo that before resolving b/c.txt").await
    }

    #[tokio::test]
    async fn when_renamed_locally() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.ws.rename("a.txt", "z.txt")?;
        rename_file(&m.ws.dir, &rp("a.txt"), rp("z.txt")).await?;
        assert_refused(&m, "a.txt", "a.txt has been renamed, so undo that before resolving it").await
    }

    #[tokio::test]
    async fn over_a_folder_made_locally_holding_an_add() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.ws.remove("a.txt")?;
        m.ws.write("a.txt/x.txt", "local")?;
        refresh_pending(&m.ws.dir).await?;
        assert_eq!(m.ws.pending().await?, ["a.txt/: Changed", "a.txt/x.txt: Add"]);
        assert_refused(&m, "a.txt", "a.txt has pending changes in it, so undo them before resolving it").await
    }

    #[tokio::test]
    async fn in_a_folder_made_a_file_locally() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.ws.remove("b")?;
        m.ws.write("b", "local")?;
        refresh_pending(&m.ws.dir).await?;
        assert_eq!(m.ws.pending().await?, ["b: Changed", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete"]);
        assert_refused(&m, "b/c.txt", "b has been made a file, so undo that before resolving b/c.txt").await
    }

    #[tokio::test]
    async fn in_a_folder_made_a_file_without_being_recorded() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.ws.remove("b")?;
        m.ws.write("b", "local")?;
        assert_refused(&m, "b/c.txt", "b has been made a file, so undo that before resolving b/c.txt").await
    }
}

/// The tool opened, but gave nothing to resolve with.
mod tool_failed {
    use super::*;

    #[tokio::test]
    async fn when_it_closes_without_saving() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        m.set_tool("close-and-fail \"$MERGED\"")?;
        let unchanged = Unchanged::before(&m.ws).await?;
        let status = if cfg!(windows) { "exit code: 2" } else { "exit status: 2" };
        assert_eq!(m.run_error("a.txt").await, format!("The merge tool closed without saving ({status}), so a.txt is still unresolved"));
        unchanged.check(&m.ws).await
    }

    #[tokio::test]
    async fn when_it_isnt_there() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let program = m.home.config_path.with_file_name("no such tool");
        m.set_merge_tool(MergeTool::Custom { exec: format!("\"{}\" \"$MERGED\"", program.display()) })?;
        let unchanged = Unchanged::before(&m.ws).await?;
        let err = m.run_error("a.txt").await;
        // The OS's error comes between them
        assert!(err.starts_with(&format!("Couldn't run merge tool {}: ", program.display())), "{err}");
        assert!(err.ends_with(", so a.txt is still unresolved"), "{err}");
        unchanged.check(&m.ws).await
    }
}

/// `resolve_conflict_with_merge_tool_output` refusing a result when the workspace or the merge changed while the tool
/// was open, leaving the disk, the pending changes and the merge as they were.
mod resolve_refused {
    use super::*;

    async fn assert_refused(m: &Merging, output: &MergeToolOutput, message: &str) -> Result<(), anyhow::Error> {
        let unchanged = Unchanged::before(&m.ws).await?;
        assert_eq!(m.resolve_error(output).await, message);
        unchanged.check(&m.ws).await
    }

    #[tokio::test]
    async fn when_resolved_another_way_meanwhile() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        resolve_conflicts(&m.ws.dir, &[rp("a.txt")], KeepSide::Incoming).await?;
        assert_refused(&m, &output, "a.txt has already been resolved, so undo its resolution first").await
    }

    #[tokio::test]
    async fn when_the_merge_was_cancelled_meanwhile() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        cancel_merge(&m.ws.dir).await?;
        assert_refused(&m, &output, "No active merge").await
    }

    #[tokio::test]
    async fn when_the_merge_was_applied_meanwhile() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        resolve_conflicts(&m.ws.dir, &[rp("a.txt"), rp("b/c.txt")], KeepSide::Workspace).await?;
        apply_merge(&m.ws.dir).await?;
        assert_refused(&m, &output, "Merge has already been applied").await
    }

    #[tokio::test]
    async fn when_renamed_meanwhile() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        m.ws.rename("a.txt", "z.txt")?;
        rename_file(&m.ws.dir, &rp("a.txt"), rp("z.txt")).await?;
        assert_refused(&m, &output, "a.txt has been renamed, so undo that before resolving it").await
    }

    #[tokio::test]
    async fn in_a_folder_deleted_meanwhile() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("b/c.txt").await?;
        m.ws.remove("b")?;
        delete_file(&m.ws.dir, &m.ws.path("b")).await?;
        assert_refused(&m, &output, "b has been deleted or renamed, so undo that before resolving b/c.txt").await
    }

    // Writing the result would delete the folder and the file added in it
    #[tokio::test]
    async fn over_a_folder_made_meanwhile_holding_an_add() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("a.txt").await?;
        m.ws.remove("a.txt")?;
        m.ws.write("a.txt/x.txt", "local")?;
        refresh_pending(&m.ws.dir).await?;
        assert_eq!(m.ws.pending().await?, ["a.txt/: Changed", "a.txt/x.txt: Add"]);
        assert_refused(&m, &output, "a.txt has pending changes in it, so undo them before resolving it").await
    }

    #[tokio::test]
    async fn in_a_folder_made_a_file_meanwhile() -> Result<(), anyhow::Error> {
        let m = Merging::new().await?;
        let output = m.run("b/c.txt").await?;
        m.ws.remove("b")?;
        m.ws.write("b", "local")?;
        assert_refused(&m, &output, "b has been made a file, so undo that before resolving b/c.txt").await
    }
}
