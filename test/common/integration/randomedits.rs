//! Random sequences of edits to a workspace's files and folders, each recorded as the GUI's watcher does (`add_file`,
//! `change_file`, `delete_file`, `rename_file`) or by `refresh_pending`, as when a workspace is opened after edits the
//! watcher didn't see. After every step the pending changes must describe what's on disk
//! (`TestWorkspace::disk_mismatches`), and `refresh_pending` must find nothing more to record; at the end `undo` must
//! put back the committed tree.

use common::{
    testing::{TestWorkspace, Tree, TreeEntry},
    workspace::op::{
        addfile::add_file,
        changefile::change_file,
        deletefile::delete_file,
        pending::refresh_pending,
        renamefile::rename_file,
        undo::undo,
    },
};
use proptest::prelude::*;

/// An edit to the disk, as a person or a tool makes it.
#[derive(Clone, Debug)]
enum Edit {
    /// Writes a file with contents no other write has, making the folders it's in.
    Write(String),
    /// Makes a folder, and the folders it's in.
    Mkdir(String),
    /// Deletes a file, or a folder and everything in it.
    Remove(String),
    /// Renames a file or folder to a path in a folder that's there, replacing a file with a file.
    Rename(String, String),
}

/// What's at a path on disk: `None` for nothing, `Some(true)` for a folder.
fn is_dir(ws: &TestWorkspace, path: &str) -> Option<bool> {
    std::fs::symlink_metadata(ws.path(path)).ok().map(|metadata| metadata.is_dir())
}

/// The folders `path` is in, outermost first, then `path`.
fn ancestors_and_self(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(i, _)| &path[..i]).chain([path])
}

/// Whether every folder `path` is in is a folder, or isn't there yet.
fn can_be_made(ws: &TestWorkspace, path: &str) -> bool {
    ancestors_and_self(path).filter(|ancestor| *ancestor != path).all(|ancestor| is_dir(ws, ancestor) != Some(false))
}

/// The outermost of `path` and the folders it's in that isn't there, which the watcher tells `add_file` about.
fn outermost_missing(ws: &TestWorkspace, path: &str) -> String {
    ancestors_and_self(path).find(|ancestor| is_dir(ws, ancestor).is_none()).unwrap_or(path).to_string()
}

async fn add(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    add_file(&ws.dir, &ws.path(path), path.to_string()).await
}

/// Makes the edit on disk and records it, as the watcher does or with `refresh_pending` (`by_refresh`), giving what it
/// did, or `None` if it can't be made where things are now. `step` makes each write's contents different.
async fn apply(ws: &TestWorkspace, edit: &Edit, by_refresh: bool, step: usize) -> Result<Option<String>, anyhow::Error> {
    let description = match edit {
        Edit::Write(path) => {
            if !can_be_made(ws, path) || is_dir(ws, path) == Some(true) { return Ok(None); }
            let existed = is_dir(ws, path).is_some();
            let added = outermost_missing(ws, path);
            ws.write(path, format!("write {step}"))?;
            match (by_refresh, existed) {
                (true, _) => {},
                (false, true) => change_file(&ws.dir, &ws.path(path)).await?,
                (false, false) => add(ws, &added).await?,
            }
            format!("write {path}")
        },
        Edit::Mkdir(path) => {
            if !can_be_made(ws, path) || is_dir(ws, path).is_some() { return Ok(None); }
            let added = outermost_missing(ws, path);
            ws.mkdir(path)?;
            if !by_refresh { add(ws, &added).await?; }
            format!("mkdir {path}")
        },
        Edit::Remove(path) => {
            if is_dir(ws, path).is_none() { return Ok(None); }
            ws.remove(path)?;
            if !by_refresh { delete_file(&ws.dir, &ws.path(path)).await?; }
            format!("remove {path}")
        },
        Edit::Rename(from, to) => {
            let Some(from_is_dir) = is_dir(ws, from) else { return Ok(None); };
            let folder_is_there = to.rsplit_once('/').is_none_or(|(folder, _)| is_dir(ws, folder) == Some(true));
            let replaces_a_file_with_a_file = match is_dir(ws, to) {
                None => true,
                Some(to_is_dir) => !from_is_dir && !to_is_dir,
            };
            let into_itself = to == from || to.starts_with(&format!("{from}/"));
            if !folder_is_there || !replaces_a_file_with_a_file || into_itself { return Ok(None); }
            ws.rename(from, to)?;
            if !by_refresh { rename_file(&ws.dir, from, to.clone()).await?; }
            format!("rename {from} to {to}")
        },
    };
    Ok(Some(match by_refresh {
        true => {
            refresh_pending(&ws.dir).await?;
            format!("{description}, refresh_pending")
        },
        false => description,
    }))
}

/// Starts from `tree`, makes each edit that can be made and checks the pending changes after each, then undoes them.
async fn check(tree: &Tree, edits: &[(Edit, bool)]) -> Result<(), anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(tree).await?;
    let mut done = vec![];
    for (step, (edit, by_refresh)) in edits.iter().enumerate() {
        let Some(description) = apply(&ws, edit, *by_refresh, step).await? else { continue; };
        done.push(description);
        let mismatches = ws.disk_mismatches().await?;
        let pending = ws.pending().await?;
        anyhow::ensure!(mismatches.is_empty(), "After {done:#?}\nthe pending changes don't describe the disk:\n{}\npending:\n{}", mismatches.join("\n"), pending.join("\n"));
        refresh_pending(&ws.dir).await?;
        let refreshed = ws.pending().await?;
        anyhow::ensure!(refreshed == pending, "After {done:#?}\nrefresh_pending changed the pending changes from\n{}\nto\n{}", pending.join("\n"), refreshed.join("\n"));
    }

    undo(ws.dir.clone()).await?;
    let (disk, pending) = (ws.disk_tree()?, ws.pending().await?);
    anyhow::ensure!(disk == *tree && pending.is_empty(), "After {done:#?}\nand undo, the disk is\n{disk:?}\nand pending is\n{}", pending.join("\n"));
    Ok(())
}

/// Up to three levels of names from `a`, `b` and `c`, so edits often meet.
fn any_path() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a", "b", "c"]), 1..=3).prop_map(|names| names.join("/"))
}

/// Files with one of two contents and empty folders, skipping any that would clash with one already there.
fn any_tree() -> impl Strategy<Value = Tree> {
    prop::collection::vec((any_path(), prop::option::of(prop::sample::select(vec!["1", "2"]))), 0..10).prop_map(|entries| {
        entries.into_iter().fold(Tree::new(), |tree, (path, contents)| {
            let in_a_file = path.match_indices('/').any(|(i, _)| matches!(tree.get(&path[..i]), Some(TreeEntry::File(_))));
            match (contents, tree.get(&path)) {
                _ if in_a_file => tree,
                (Some(contents), None | Some(TreeEntry::File(_))) => tree.file(&path, contents),
                (None, None | Some(TreeEntry::Dir)) => tree.dir(&path),
                _ => tree,
            }
        })
    })
}

fn any_edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        any_path().prop_map(Edit::Write),
        any_path().prop_map(Edit::Mkdir),
        any_path().prop_map(Edit::Remove),
        (any_path(), any_path()).prop_map(|(from, to)| Edit::Rename(from, to)),
        // A rename in its folder, which is kept as one rather than a delete and an add
        (any_path(), prop::sample::select(vec!["a", "b", "c"])).prop_map(|(from, name)| {
            let to = match from.rsplit_once('/') {
                Some((folder, _)) => format!("{folder}/{name}"),
                None => name.to_string(),
            };
            Edit::Rename(from, to)
        }),
    ]
}

proptest! {
    // Each case builds a workspace on disk and checks it after every step, so fewer cases than the default
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_pending_changes_always_describe_the_disk(tree in any_tree(), edits in prop::collection::vec((any_edit(), any::<bool>()), 1..16)) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        if let Err(err) = runtime.block_on(check(&tree, &edits)) {
            prop_assert!(false, "{err:#}");
        }
    }
}
