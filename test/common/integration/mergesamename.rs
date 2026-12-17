//! A merge whose incoming side adds a name that some systems read as one the workspace's side keeps in the same folder
//! (`foo.txt` beside `Foo.txt`, by `paths::name_key`). No commit can hold both, so `merge` gives it as a conflict at the
//! added path, naming the workspace's path, rather than as a clean add. Only one side can be kept: keeping the incoming
//! side deletes the workspace's file or folder and writes the incoming one with everything in it, both merged, and
//! keeping the workspace's side leaves the incoming one out, merging nothing. There's nothing for a merge tool to merge.
//!
//! The tests never have both names on disk at once, so they also run where file systems ignore case, where the two are
//! one path.

use common::{
    client::merge::{KeepSide, apply_merge, cancel_merge, resolve_conflicts, unresolve_conflict},
    db::{
        file::{FileEntry, FileId},
        op::merge::{ConflictKind, MergeConflict, MergeFileType},
    },
    testing::{TestWorkspace, Tree, rp},
    workspace::{
        activemerge::ActiveMerge,
        mergedfile::{MergedFile, MergedFileType},
        op::{addfile::add_file, changefile::change_file, deletefile::delete_file, pending::refresh_pending, renamefile::rename_file},
    },
};
use rstest::rstest;

fn base_tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
}

/// The workspace's commit: `Foo.txt` and a folder `Dir` added.
fn workspace_tree() -> Tree {
    base_tree().file("Foo.txt", "workspace").file("Dir/w.txt", "w")
}

/// The incoming commit: `foo.txt` and a folder `dir` added, which clash with the workspace's, and a clean add.
fn incoming_tree() -> Tree {
    base_tree().file("foo.txt", "incoming").file("dir/i.txt", "i").file("dir/sub/j.txt", "j").file("n.txt", "n")
}

/// A workspace merging the incoming tree, with a conflict at `dir` and at `foo.txt`, and nothing resolved.
async fn clashing() -> Result<TestWorkspace, anyhow::Error> {
    let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming_tree()).await?;
    assert_eq!(conflicts(&ws).await?, ["dir: unresolved, same name as Dir", "foo.txt: unresolved, same name as Foo.txt"]);
    Ok(ws)
}

/// The merge's conflicts, in its order, each as its path, its resolution and the workspace's path it clashes with.
async fn conflicts(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    Ok(merge_conflicts(ws).await?.iter().map(|conflict| {
        let resolution = conflict.resolution.map(|resolution| format!("{resolution:?}")).unwrap_or_else(|| "unresolved".to_owned());
        match &conflict.kind {
            ConflictKind::Contents => format!("{}: {resolution}", conflict.path),
            ConflictKind::SameName { workspace_path } => format!("{}: {resolution}, same name as {workspace_path}", conflict.path),
        }
    }).collect())
}

async fn merge_conflicts(ws: &TestWorkspace) -> Result<Vec<MergeConflict>, anyhow::Error> {
    match ws.active_merge().await? {
        Some(ActiveMerge::ResolvingMerge { conflicts, .. }) => Ok(conflicts.0),
        merge => panic!("The merge isn't being resolved: {merge:?}"),
    }
}

/// The merge's clean files, in its order, each as its path (ending in `/` for a folder) and kind.
async fn clean_files(ws: &TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    let Some(ActiveMerge::ResolvingMerge { clean_files, .. }) = ws.active_merge().await? else {
        panic!("The merge isn't being resolved");
    };
    Ok(clean_files.iter().map(|clean_file| {
        let slash = if clean_file.is_dir { "/" } else { "" };
        let kind = match clean_file.merge_file_type {
            MergeFileType::Add { .. } => "Add",
            MergeFileType::Changed { .. } => "Changed",
            MergeFileType::Delete { .. } => "Delete",
        };
        format!("{}{slash}: {kind}", clean_file.path)
    }).collect())
}

async fn resolve(ws: &TestWorkspace, path: &str, resolution: KeepSide) -> Result<(), anyhow::Error> {
    resolve_conflicts(&ws.dir, &[rp(path)], resolution).await
}

async fn resolve_error(ws: &TestWorkspace, path: &str, resolution: KeepSide) -> String {
    match resolve(ws, path, resolution).await {
        Ok(()) => panic!("{path} was resolved, not refused"),
        Err(err) => err.to_string(),
    }
}

/// The `FileId` the workspace's commit has at `path`.
async fn workspace_file_id(ws: &mut TestWorkspace, path: &str) -> Result<FileId, anyhow::Error> {
    let commit = ws.working_commit().await?.expect("No commit");
    Ok(ws.repo.file_ids(commit).await?[path])
}

/// The `FileId` the incoming commit has at `path`.
async fn incoming_file_id(ws: &mut TestWorkspace, path: &str) -> Result<FileId, anyhow::Error> {
    let from = *ws.active_merge().await?.expect("No merge").from_commit_id();
    Ok(ws.repo.file_ids(from).await?[path])
}

/// The merged file at `path`.
async fn merged_file(ws: &TestWorkspace, path: &str) -> Result<MergedFile, anyhow::Error> {
    let active_merge = ws.active_merge().await?.expect("No merge");
    Ok(active_merge.merged_files().iter().find(|merged_file| merged_file.path == rp(path)).cloned().expect("Not merged"))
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

/// What `merge` gives, through the merge `TestWorkspace::merging` starts.
mod found {
    use super::*;

    #[tokio::test]
    async fn a_file_and_a_folder_with_what_it_holds_come_out_of_the_clean_files() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        assert_eq!(clean_files(&ws).await?, ["n.txt: Add"]);

        // `from` is the workspace's side and `to` the incoming one, and, as for a file both sides added, there's no
        // common ancestor
        let foo = MergeConflict {
            path: rp("foo.txt"),
            from: workspace_file_id(&mut ws, "Foo.txt").await?,
            ancestor: None,
            to: incoming_file_id(&mut ws, "foo.txt").await?,
            resolution: None,
            kind: ConflictKind::SameName { workspace_path: rp("Foo.txt") },
        };
        assert_eq!(merge_conflicts(&ws).await?[1], foo);
        assert_eq!(merge_conflicts(&ws).await?[0].from, workspace_file_id(&mut ws, "Dir").await?);
        assert_eq!(merge_conflicts(&ws).await?[0].to, incoming_file_id(&mut ws, "dir").await?);
        assert_eq!(merge_conflicts(&ws).await?[0].ancestor, None);
        Ok(())
    }

    #[rstest]
    #[case::by_case("Foo.txt", "foo.txt")]
    #[case::by_normalization("cafe\u{301}.txt", "caf\u{e9}.txt")]
    #[case::by_case_folding_to_two_letters("STRASSE.txt", "stra\u{df}e.txt")]
    #[case::in_a_folder_both_have("b/Foo.txt", "b/foo.txt")]
    #[tokio::test]
    async fn names_that_are_one_name_on_some_system(#[case] workspace_path: &str, #[case] incoming_path: &str) -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &base_tree().file(workspace_path, "w"), &base_tree().file(incoming_path, "i")).await?;
        assert_eq!(conflicts(&ws).await?, [format!("{incoming_path}: unresolved, same name as {workspace_path}")]);
        assert!(clean_files(&ws).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_rename_only_by_case_on_one_side_and_an_edit_on_the_other() -> Result<(), anyhow::Error> {
        // The incoming side deletes `Foo.txt` and adds `foo.txt`. The delete isn't clean, as the workspace changed it,
        // so `Foo.txt` stays, and the add would join it.
        let ancestor = base_tree().file("Foo.txt", "foo");
        let (ws, _) = TestWorkspace::merging(&ancestor, &ancestor.clone().file("Foo.txt", "edited"), &base_tree().file("foo.txt", "foo")).await?;
        assert_eq!(conflicts(&ws).await?, ["foo.txt: unresolved, same name as Foo.txt"]);
        assert!(clean_files(&ws).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_renamed_only_by_case_on_one_side_and_edited_in_on_the_other() -> Result<(), anyhow::Error> {
        // The delete of what the workspace left as it was is still clean
        let ancestor = base_tree().file("Dir/x.txt", "x").file("Dir/y.txt", "y");
        let workspace = ancestor.clone().file("Dir/x.txt", "edited");
        let incoming = base_tree().file("dir/x.txt", "x").file("dir/y.txt", "y");
        let (ws, _) = TestWorkspace::merging(&ancestor, &workspace, &incoming).await?;
        assert_eq!(conflicts(&ws).await?, ["dir: unresolved, same name as Dir"]);
        assert_eq!(clean_files(&ws).await?, ["Dir/y.txt: Delete"]);
        Ok(())
    }

    #[tokio::test]
    async fn beside_a_conflict_of_contents() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &base_tree().file("a.txt", "w").file("B.txt", "w"), &base_tree().file("a.txt", "i").file("b.txt", "i")).await?;
        assert_eq!(conflicts(&ws).await?, ["a.txt: unresolved", "b.txt: unresolved, same name as B.txt"]);
        Ok(())
    }

    #[rstest]
    #[case::of_a_file(base_tree().file("Foo.txt", "foo"), base_tree().file("foo.txt", "foo"), &["Foo.txt: Delete", "foo.txt: Add"])]
    #[case::of_a_folder(base_tree().file("Dir/x.txt", "x"), base_tree().file("dir/x.txt", "x"), &["Dir/: Delete", "Dir/x.txt: Delete", "dir/: Add", "dir/x.txt: Add"])]
    #[tokio::test]
    async fn not_for_a_rename_only_by_case_the_workspace_left_as_it_was(#[case] ancestor: Tree, #[case] incoming: Tree, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        // The workspace's name is deleted cleanly, so the merge has only the incoming one
        let (ws, _) = TestWorkspace::merging(&ancestor, &ancestor, &incoming).await?;
        assert!(conflicts(&ws).await?.is_empty());
        assert_eq!(clean_files(&ws).await?, expected);
        Ok(())
    }

    #[rstest]
    #[case::in_different_folders(base_tree().file("a/Foo.txt", "w"), base_tree().file("b/foo.txt", "i"), &["b/foo.txt: Add"])]
    #[case::that_look_alike(base_tree().file("A.txt", "w"), base_tree().file("\u{c5}.txt", "i"), &["\u{c5}.txt: Add"])]
    #[tokio::test]
    async fn not_for_different_names(#[case] workspace: Tree, #[case] incoming: Tree, #[case] expected: &[&str]) -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &workspace, &incoming).await?;
        assert!(conflicts(&ws).await?.is_empty());
        assert_eq!(clean_files(&ws).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn not_for_exactly_the_same_name() -> Result<(), anyhow::Error> {
        // Both sides made the file, so it's a conflict of contents
        let (ws, _) = TestWorkspace::merging(&base_tree(), &base_tree().file("foo.txt", "w"), &base_tree().file("foo.txt", "i")).await?;
        assert_eq!(conflicts(&ws).await?, ["foo.txt: unresolved"]);
        Ok(())
    }
}

mod resolved {
    use super::*;

    #[tokio::test]
    async fn keep_incoming_replaces_the_workspaces_file() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        resolve(&ws, "foo.txt", KeepSide::Incoming).await?;

        // The clean add isn't written until the merge is applied
        assert_eq!(ws.disk_tree()?, workspace_tree().without("Foo.txt").file("foo.txt", "incoming"));
        assert!(ws.pending().await?.is_empty());
        assert_eq!(conflicts(&ws).await?, ["dir: unresolved, same name as Dir", "foo.txt: KeepIncoming, same name as Foo.txt"]);
        assert_eq!(ws.merged().await?, ["Foo.txt: Delete (KeepIncoming)", "foo.txt: Add (KeepIncoming)"]);
        let deleted = merged_file(&ws, "Foo.txt").await?;
        assert_eq!(deleted.merged_file_type, MergedFileType::Delete { delete_file_id: workspace_file_id(&mut ws, "Foo.txt").await?, is_dir: false });
        assert_eq!(deleted.pre_merge, None);
        let added = merged_file(&ws, "foo.txt").await?;
        let incoming_id = incoming_file_id(&mut ws, "foo.txt").await?;
        assert!(matches!(added.merged_file_type, MergedFileType::Add { added_file_id, entry: FileEntry::File(_) } if added_file_id == incoming_id));
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_incoming_replaces_the_workspaces_folder_with_what_the_incoming_one_holds() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        resolve(&ws, "dir", KeepSide::Incoming).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().without("Dir").file("dir/i.txt", "i").file("dir/sub/j.txt", "j"));
        // Everything in the workspace's folder is merged as deleted with it
        assert_eq!(ws.merged().await?, [
            "Dir/: Delete (KeepIncoming)",
            "Dir/w.txt: Delete (KeepIncoming)",
            "dir/: Add (KeepIncoming)",
            "dir/i.txt: Add (KeepIncoming)",
            "dir/sub/: Add (KeepIncoming)",
            "dir/sub/j.txt: Add (KeepIncoming)",
        ]);
        let added = merged_file(&ws, "dir/sub/j.txt").await?;
        let incoming_id = incoming_file_id(&mut ws, "dir/sub/j.txt").await?;
        assert!(matches!(added.merged_file_type, MergedFileType::Add { added_file_id, entry: FileEntry::File(_) } if added_file_id == incoming_id));
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_workspace_changes_and_merges_nothing() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        resolve_conflicts(&ws.dir, &[rp("dir"), rp("foo.txt")], KeepSide::Workspace).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree());
        assert!(ws.pending().await?.is_empty());
        assert_eq!(conflicts(&ws).await?, ["dir: KeepWorkspace, same name as Dir", "foo.txt: KeepWorkspace, same name as Foo.txt"]);
        assert!(ws.merged().await?.is_empty());
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_workspace_leaves_a_local_edit_pending() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        ws.write("Foo.txt", "local")?;
        change_file(&ws.dir, &ws.path("Foo.txt")).await?;
        resolve(&ws, "foo.txt", KeepSide::Workspace).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().file("Foo.txt", "local"));
        assert_eq!(ws.pending().await?, ["Foo.txt: Changed"]);
        assert!(ws.merged().await?.is_empty());
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn and_the_merge_is_applied_with_them() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        resolve(&ws, "dir", KeepSide::Incoming).await?;
        resolve(&ws, "foo.txt", KeepSide::Workspace).await?;
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().without("Dir").file("dir/i.txt", "i").file("dir/sub/j.txt", "j").file("n.txt", "n"));
        assert_eq!(ws.merged().await?, [
            "Dir/: Delete (KeepIncoming)",
            "Dir/w.txt: Delete (KeepIncoming)",
            "dir/: Add (KeepIncoming)",
            "dir/i.txt: Add (KeepIncoming)",
            "dir/sub/: Add (KeepIncoming)",
            "dir/sub/j.txt: Add (KeepIncoming)",
            "n.txt: Add",
        ]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_incoming_of_a_rename_only_by_case_drops_the_workspaces_edit() -> Result<(), anyhow::Error> {
        // Keeping one side keeps it whole
        let ancestor = base_tree().file("Foo.txt", "foo");
        let (mut ws, _) = TestWorkspace::merging(&ancestor, &ancestor.clone().file("Foo.txt", "edited"), &base_tree().file("foo.txt", "foo")).await?;
        resolve(&ws, "foo.txt", KeepSide::Incoming).await?;
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, base_tree().file("foo.txt", "foo"));
        assert_eq!(ws.merged().await?, ["Foo.txt: Delete (KeepIncoming)", "foo.txt: Add (KeepIncoming)"]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_incoming_of_a_folder_renamed_only_by_case_beside_a_clean_delete_in_it() -> Result<(), anyhow::Error> {
        // The clean delete of `Dir/y.txt` went with the folder, which the resolution merged with what it held, so it's
        // neither merged again nor made. Where file systems ignore case, making it used to delete the incoming
        // `dir/y.txt` written in its place.
        let ancestor = base_tree().file("Dir/x.txt", "x").file("Dir/y.txt", "y");
        let workspace = ancestor.clone().file("Dir/x.txt", "edited");
        let incoming = base_tree().file("dir/x.txt", "x").file("dir/y.txt", "y");
        let (mut ws, _) = TestWorkspace::merging(&ancestor, &workspace, &incoming).await?;
        resolve(&ws, "dir", KeepSide::Incoming).await?;
        apply_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, incoming);
        assert_eq!(ws.merged().await?, [
            "Dir/: Delete (KeepIncoming)",
            "Dir/x.txt: Delete (KeepIncoming)",
            "Dir/y.txt: Delete (KeepIncoming)",
            "dir/: Add (KeepIncoming)",
            "dir/x.txt: Add (KeepIncoming)",
            "dir/y.txt: Add (KeepIncoming)",
        ]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn keep_incoming_deletes_ignored_files_in_the_workspaces_folder() -> Result<(), anyhow::Error> {
        // Unlike a folder the merge deletes: where case is kept, a folder left for them would be a new folder of the
        // workspace's name, bringing the clash back with the next commit
        let workspace = workspace_tree().file(".pvcsignore", "*.tmp");
        let (mut ws, _) = TestWorkspace::merging(&base_tree(), &workspace, &incoming_tree()).await?;
        ws.write("Dir/cache.tmp", "ignored")?;
        ws.write("Dir/sub/more.tmp", "ignored")?;
        resolve(&ws, "dir", KeepSide::Incoming).await?;

        assert_eq!(ws.disk_tree()?, workspace.without("Dir").file("dir/i.txt", "i").file("dir/sub/j.txt", "j"));
        assert!(ws.pending().await?.is_empty());
        assert_refresh_changes_nothing(&mut ws).await
    }
}

mod resolve_refused {
    use super::*;

    #[tokio::test]
    async fn keep_incoming_over_a_local_edit_of_the_workspaces_file() -> Result<(), anyhow::Error> {
        // Either name is replaced, so neither can hold a change of its own
        let ws = clashing().await?;
        ws.write("Foo.txt", "local")?;
        change_file(&ws.dir, &ws.path("Foo.txt")).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, "foo.txt", KeepSide::Incoming).await, "Foo.txt has a pending change, so undo it before resolving foo.txt");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn keep_incoming_over_a_local_delete_of_the_workspaces_file() -> Result<(), anyhow::Error> {
        let ws = clashing().await?;
        ws.remove("Foo.txt")?;
        delete_file(&ws.dir, &ws.path("Foo.txt")).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, "foo.txt", KeepSide::Incoming).await, "Foo.txt has a pending change, so undo it before resolving foo.txt");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn keep_incoming_over_a_local_add_in_the_workspaces_folder() -> Result<(), anyhow::Error> {
        let ws = clashing().await?;
        ws.write("Dir/new.txt", "new")?;
        add_file(&ws.dir, &ws.path("Dir/new.txt"), rp("Dir/new.txt")).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, "dir", KeepSide::Incoming).await, "Dir/new.txt has a pending change, so undo it before resolving dir");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn keep_incoming_in_a_folder_renamed_locally() -> Result<(), anyhow::Error> {
        let (ws, _) = TestWorkspace::merging(&base_tree(), &base_tree().file("b/Foo.txt", "w"), &base_tree().file("b/foo.txt", "i")).await?;
        ws.rename("b", "b2")?;
        rename_file(&ws.dir, &rp("b"), rp("b2")).await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, "b/foo.txt", KeepSide::Incoming).await, "b has been deleted or renamed, so undo that before resolving b/foo.txt");
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn when_already_resolved() -> Result<(), anyhow::Error> {
        let ws = clashing().await?;
        resolve(&ws, "foo.txt", KeepSide::Incoming).await?;
        resolve(&ws, "dir", KeepSide::Workspace).await?;
        let unchanged = Unchanged::before(&ws).await?;
        for (path, resolution) in [("foo.txt", KeepSide::Workspace), ("dir", KeepSide::Incoming)] {
            assert_eq!(resolve_error(&ws, path, resolution).await, format!("{path} has already been resolved, so undo its resolution first"));
        }
        unchanged.check(&ws).await
    }

    #[tokio::test]
    async fn at_the_workspaces_path() -> Result<(), anyhow::Error> {
        // The conflict is at the incoming path
        let ws = clashing().await?;
        let unchanged = Unchanged::before(&ws).await?;
        assert_eq!(resolve_error(&ws, "Foo.txt", KeepSide::Incoming).await, "No conflict found for Foo.txt");
        unchanged.check(&ws).await
    }
}

mod unresolved {
    use super::*;

    /// Checks the merge is back where `clashing` left it.
    async fn assert_unresolved(ws: &mut TestWorkspace) -> Result<(), anyhow::Error> {
        assert_eq!(ws.disk_tree()?, workspace_tree());
        assert!(ws.pending().await?.is_empty());
        assert_eq!(conflicts(ws).await?, ["dir: unresolved, same name as Dir", "foo.txt: unresolved, same name as Foo.txt"]);
        assert!(ws.merged().await?.is_empty());
        assert_refresh_changes_nothing(ws).await
    }

    #[rstest]
    #[case::a_file("foo.txt", KeepSide::Incoming)]
    #[case::a_folder("dir", KeepSide::Incoming)]
    #[case::a_file_kept_as_the_workspaces("foo.txt", KeepSide::Workspace)]
    #[case::a_folder_kept_as_the_workspaces("dir", KeepSide::Workspace)]
    #[tokio::test]
    async fn puts_back_the_workspaces_side(#[case] path: &str, #[case] resolution: KeepSide) -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        resolve(&ws, path, resolution).await?;
        unresolve_conflict(&ws.dir, &rp(path)).await?;
        assert_unresolved(&mut ws).await
    }

    #[tokio::test]
    async fn leaves_the_other_resolution() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        resolve_conflicts(&ws.dir, &[rp("dir"), rp("foo.txt")], KeepSide::Incoming).await?;
        unresolve_conflict(&ws.dir, &rp("dir")).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree().without("Foo.txt").file("foo.txt", "incoming"));
        assert_eq!(conflicts(&ws).await?, ["dir: unresolved, same name as Dir", "foo.txt: KeepIncoming, same name as Foo.txt"]);
        assert_eq!(ws.merged().await?, ["Foo.txt: Delete (KeepIncoming)", "foo.txt: Add (KeepIncoming)"]);
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn and_resolved_again_the_other_way() -> Result<(), anyhow::Error> {
        let mut ws = clashing().await?;
        resolve(&ws, "dir", KeepSide::Incoming).await?;
        unresolve_conflict(&ws.dir, &rp("dir")).await?;
        resolve(&ws, "dir", KeepSide::Workspace).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree());
        assert!(ws.merged().await?.is_empty());
        assert_refresh_changes_nothing(&mut ws).await
    }

    #[tokio::test]
    async fn refused_once_the_incoming_file_has_been_changed() -> Result<(), anyhow::Error> {
        let ws = clashing().await?;
        resolve(&ws, "dir", KeepSide::Incoming).await?;
        ws.write("dir/i.txt", "edited")?;
        change_file(&ws.dir, &ws.path("dir/i.txt")).await?;
        let unchanged = Unchanged::before(&ws).await?;
        let Err(err) = unresolve_conflict(&ws.dir, &rp("dir")).await else { panic!("dir was unresolved, not refused") };
        assert_eq!(err.to_string(), "dir/i.txt has been changed since the merge, so undo that first");
        unchanged.check(&ws).await
    }
}

mod cancelled {
    use super::*;

    #[rstest]
    #[case::before_applying(false)]
    #[case::after_applying(true)]
    #[tokio::test]
    async fn puts_back_the_workspaces_side(#[case] applied: bool) -> Result<(), anyhow::Error> {
        let ws = clashing().await?;
        resolve_conflicts(&ws.dir, &[rp("dir"), rp("foo.txt")], KeepSide::Incoming).await?;
        if applied {
            apply_merge(&ws.dir).await?;
        }
        cancel_merge(&ws.dir).await?;

        assert_eq!(ws.disk_tree()?, workspace_tree());
        assert!(ws.pending().await?.is_empty());
        assert_eq!(ws.active_merge().await?, None);
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty());
        Ok(())
    }
}
