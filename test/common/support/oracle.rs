//! An oracle for the pending changes: whether they, on top of the commit the workspace works from, describe what's on
//! disk.
//!
//! [`TestWorkspace::disk_mismatches`] builds what the disk should hold from the committed tree and the pending rows,
//! then compares it with the disk. It works from the rows alone, the way `commit` and `undo` read them, and not from
//! how the operations recorded them, so any route to a state can be checked the same way: the GUI's watcher calling
//! `add_file` and the rest, `refresh_pending`, `undo`, `rebuild_pending`, or rows written by hand.
//!
//! What the disk should hold, path by path:
//!
//! - Each committed file or folder at its working path: the path its folder has now (through the renames of the
//!   folders it's in) and its own name, or the name its `Renamed` row gives. Renames are in place, so a `Renamed` or
//!   `RenamedAndChanged` row must be in the folder the committed one is in now.
//! - As committed, unless it's `Changed` or `RenamedAndChanged`: then a file or a folder, as the row's `is_dir` says,
//!   whatever its contents. A committed folder that's still a folder is never `Changed`.
//! - Nothing for what a `Delete` names. The row is at the path the deleted item would have without its own rename (in
//!   the folder it's in now, under its committed name). Everything in a deleted folder has a `Delete` of its own.
//! - A file or a folder, as `is_dir` says, at each `Add`. Everything in an added folder has an `Add` of its own. An
//!   `Add` can't be where something committed is, or was before it was deleted or renamed: that path is `Changed`.
//! - Each row names a different committed file or folder, and every path is in a folder.
//!
//! The disk is compared with that, leaving out what isn't tracked and is ignored, as `refresh_pending` does: a path is
//! tracked if something should be there or something committed was there before it was deleted or renamed (a file
//! written where a tracked file was deleted is a change, whatever the rules say). What the merge deleted doesn't count:
//! it's gone from what pending changes are made on top of, so a file written there again is new, and left out if it's
//! ignored. Ignored rules are read from the `.pvcsignore` files on disk now, by `Ignore`, which has its own tests.
//!
//! A merge's merged files are folded into the pending rows first, by `PendingFile::flatten`, as `commit` does: so the
//! rows checked are the ones a merge commit would be built from, and the rules above hold for them too. A merge being
//! resolved has only its resolved conflicts merged (its clean files aren't written yet), so it's checked the same way.
//! One exception: a `Delete` at a path the merge changed names the workspace's file or folder, but is a file or a folder
//! as the merge wrote it (a folder the merge made a file, deleted since, is a deleted file), so its `is_dir` isn't
//! checked. A commit doesn't read a delete's `is_dir`.
//!
//! Not covered: whether a `Changed` file's contents differ from what's committed (the watcher records a file written
//! again as changed whatever its contents; `refresh_pending` doesn't), or from what the merge wrote. "To be committed"
//! flags don't change what's on disk, so they aren't checked.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::bail;

use crate::{
    db::file::FileId,
    paths::RepoPath,
    workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedFileType, MergedPath}},
};

use super::{TestWorkspace, Tree, TreeEntry};

/// What should be at a path.
#[derive(Clone, PartialEq, Eq)]
enum Expected {
    /// A committed file or folder, unchanged.
    Committed(TreeEntry),
    /// A folder that's added or changed.
    Dir,
    /// A file that's added or changed, with whatever contents.
    File,
}

impl Expected {
    fn is_dir(&self) -> bool {
        matches!(self, Expected::Committed(TreeEntry::Dir) | Expected::Dir)
    }

    fn matches(&self, on_disk: &TreeEntry) -> bool {
        match self {
            Expected::Committed(entry) => entry == on_disk,
            Expected::Dir => *on_disk == TreeEntry::Dir,
            Expected::File => matches!(on_disk, TreeEntry::File(_)),
        }
    }
}

impl std::fmt::Debug for Expected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Expected::Committed(entry) => write!(f, "{entry:?}"),
            Expected::Dir => f.write_str("Dir"),
            Expected::File => f.write_str("a file"),
        }
    }
}

/// A pending row that names a committed file or folder.
struct Naming {
    path: String,
    kind: &'static str,
    /// `None` where it isn't checked.
    is_dir: Option<bool>,
}

impl TestWorkspace {
    /// Each way the pending changes and the disk disagree, one line each, sorted. Empty when the pending changes, on
    /// top of the working commit, describe exactly what's on disk (leaving out what's untracked and ignored). See the
    /// [module docs](self) for the rules. The lines look like:
    ///
    /// ```text
    /// a/b.txt: File("b") expected, File("changed") on disk
    /// gone.txt: File("g") expected, not on disk
    /// new.txt: on disk, not committed or pending
    /// x.txt: Renamed names g.txt, which is at g2.txt
    /// ```
    ///
    /// Fails on a symbolic link on disk, or a name that isn't UTF-8.
    pub async fn disk_mismatches(&mut self) -> Result<Vec<String>, anyhow::Error> {
        let (committed, file_ids) = match self.working_commit().await? {
            Some(commit_id) => (self.repo.tree(commit_id).await?, self.repo.file_ids(commit_id).await?),
            None => (Tree::new(), BTreeMap::new()),
        };
        let committed_paths = file_ids.iter().map(|(path, file_id)| (*file_id, path.as_str())).collect::<HashMap<_, _>>();
        let mut problems = vec![];

        // The rows, by the committed file or folder each names
        let mut renamed = HashMap::new();
        let mut changed = HashMap::new();
        let mut deleted = HashMap::new();
        let mut added = vec![];
        let mut named_by = HashMap::<FileId, String>::new();
        let workspace = self.workspace().await?;
        let merged_changes = workspace.merged_files().iter()
            .filter(|merged_file| matches!(merged_file.merged_file_type, MergedFileType::Changed { .. }))
            .map(|merged_file| merged_file.path.to_slash())
            .collect::<HashSet<_>>();
        for pending_file in PendingFile::flatten(workspace.workspace_id, workspace.merged_files(), &self.pending_files().await?) {
            let (kind, file_id) = match pending_file.pending_file_type {
                PendingFileType::Add => {
                    added.push((pending_file.path.to_slash(), pending_file.is_dir));
                    continue;
                },
                PendingFileType::Changed { changed_file_id } => ("Changed", changed_file_id),
                PendingFileType::Renamed { renamed_file_id } => ("Renamed", renamed_file_id),
                PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => ("RenamedAndChanged", renamed_and_changed_file_id),
                PendingFileType::Delete { delete_file_id } => ("Delete", delete_file_id),
            };
            let path = pending_file.path.to_slash();
            let Some(committed_path) = committed_paths.get(&file_id) else {
                problems.push(format!("{path}: {kind} names a file or folder that isn't committed"));
                continue;
            };
            if let Some(other_path) = named_by.get(&file_id) {
                problems.push(format!("{path}: {kind} names {committed_path}, as {other_path} does"));
                continue;
            }
            named_by.insert(file_id, path.clone());
            let is_dir = match kind == "Delete" && merged_changes.contains(&path) {
                true => None,
                false => Some(pending_file.is_dir),
            };
            let naming = || Naming { path: path.clone(), kind, is_dir };
            if matches!(kind, "Renamed" | "RenamedAndChanged") { renamed.insert(file_id, naming()); }
            if matches!(kind, "Changed" | "RenamedAndChanged") { changed.insert(file_id, naming()); }
            if kind == "Delete" { deleted.insert(file_id, naming()); }
        }

        // Where each committed file or folder is now (`working`), and where it would be without its own rename
        // (`positions`), and which of those the merge deleted. Sorted by path, so each folder comes before what's in it.
        let mut working = HashMap::<&str, String>::new();
        let mut positions = HashSet::new();
        let mut merge_deleted = HashSet::new();
        let mut expected = BTreeMap::new();
        for (committed_path, entry) in committed.entries() {
            let file_id = file_ids[committed_path];
            let (folder, name) = split(committed_path);
            let folder = match folder {
                Some(folder) => format!("{}/", working[folder]),
                None => String::new(),
            };
            let position = format!("{folder}{name}");
            let working_path = match renamed.get(&file_id) {
                Some(rename) => format!("{folder}{}", split(&rename.path).1),
                None => position.clone(),
            };
            positions.insert(position.clone());
            if matches!(MergedFile::get(workspace.merged_files(), &RepoPath::from_slash(&position)), MergedPath::Merged(MergedFile { merged_file_type: MergedFileType::Delete { .. }, .. }) | MergedPath::InDeletedFolder) {
                merge_deleted.insert(position.clone());
            }
            working.insert(committed_path, working_path.clone());

            let is_dir = *entry == TreeEntry::Dir;
            if let Some(delete) = deleted.get(&file_id) {
                check_names(&mut problems, delete, committed_path, &position, is_dir);
                continue;
            }
            // A RenamedAndChanged row is checked as a change
            if let Some(rename) = renamed.get(&file_id) && rename.kind == "Renamed" {
                check_names(&mut problems, rename, committed_path, &working_path, is_dir);
            }
            let at_path = match changed.get(&file_id) {
                Some(change) => {
                    let change_is_dir = change.is_dir == Some(true);
                    check_names(&mut problems, change, committed_path, &working_path, change_is_dir);
                    if change_is_dir && is_dir {
                        problems.push(format!("{}: {}, but it's a folder, as committed", change.path, change.kind));
                    }
                    if change_is_dir { Expected::Dir } else { Expected::File }
                },
                None => Expected::Committed(entry.clone()),
            };
            expected.insert(working_path, (at_path, committed_path.as_str()));
        }

        for (path, is_dir) in &added {
            if let Some((_, committed_path)) = expected.get(path) {
                problems.push(format!("{path}: Add, where committed {committed_path} is"));
            } else if positions.contains(path) {
                problems.push(format!("{path}: Add, where something committed was"));
            } else {
                expected.insert(path.clone(), (if *is_dir { Expected::Dir } else { Expected::File }, ""));
            }
        }
        let expected = expected.into_iter().map(|(path, (at_path, _))| (path, at_path)).collect::<BTreeMap<_, _>>();

        for path in expected.keys() {
            let Some(folder) = split(path).0 else { continue; };
            match expected.get(folder) {
                Some(at_folder) if at_folder.is_dir() => {},
                Some(at_folder) => problems.push(format!("{path}: expected in {folder}, but {at_folder:?} is expected there")),
                None => problems.push(format!("{path}: expected in {folder}, but nothing is expected there")),
            }
        }

        // What's on disk that's tracked or not ignored, as refresh_pending finds it
        let mut ignore = Ignore::new(&self.dir);
        let mut on_disk = BTreeMap::new();
        let mut left_out = HashSet::new();
        let mut ignored_folders = HashSet::new();
        let disk = self.disk_tree()?;
        for (path, entry) in disk.entries() {
            let folder = split(path).0;
            if folder.is_some_and(|folder| left_out.contains(folder)) {
                left_out.insert(path.as_str());
                continue;
            }
            let is_dir = *entry == TreeEntry::Dir;
            let is_ignored = folder.is_some_and(|folder| ignored_folders.contains(folder)) || ignore.matches(&RepoPath::from_slash(path), is_dir);
            let was_tracked = positions.contains(path) && !merge_deleted.contains(path);
            if is_ignored && !expected.contains_key(path) && !was_tracked {
                left_out.insert(path.as_str());
                continue;
            }
            if is_ignored && is_dir {
                ignored_folders.insert(path.as_str());
            }
            on_disk.insert(path.as_str(), entry);
        }

        for (path, at_path) in &expected {
            match on_disk.get(path.as_str()) {
                Some(entry) if at_path.matches(entry) => {},
                Some(entry) => problems.push(format!("{path}: {at_path:?} expected, {entry:?} on disk")),
                None => problems.push(format!("{path}: {at_path:?} expected, not on disk")),
            }
        }
        for path in on_disk.keys() {
            if !expected.contains_key(*path) {
                problems.push(format!("{path}: on disk, not committed or pending"));
            }
        }

        problems.sort();
        Ok(problems)
    }

    /// Fails, listing each line of [`disk_mismatches`](Self::disk_mismatches), unless the pending changes describe
    /// what's on disk. The message lists what's pending, and what's merged when there's a merge.
    pub async fn check_disk(&mut self) -> Result<(), anyhow::Error> {
        let mismatches = self.disk_mismatches().await?;
        if !mismatches.is_empty() {
            let merged = match self.active_merge().await? {
                Some(_) => format!("\nmerged:\n{}", self.merged().await?.join("\n")),
                None => String::new(),
            };
            bail!("The pending changes don't describe what's on disk:\n{}\npending:\n{}{merged}", mismatches.join("\n"), self.pending().await?.join("\n"));
        }
        Ok(())
    }
}

/// Checks a row names the committed `committed_path` at the path it should be at, and that its `is_dir` is right.
fn check_names(problems: &mut Vec<String>, naming: &Naming, committed_path: &str, path: &str, is_dir: bool) {
    if naming.path != path {
        problems.push(format!("{}: {} names {committed_path}, which is at {path}", naming.path, naming.kind));
    }
    if let Some(naming_is_dir) = naming.is_dir && naming_is_dir != is_dir {
        let (row, actual) = match naming_is_dir { true => ("a folder", "a file"), false => ("a file", "a folder") };
        problems.push(format!("{}: {} of {row}, but it's {actual}", naming.path, naming.kind));
    }
}

/// The folder a path is in (`None` for the workspace's own folder) and its name.
fn split(path: &str) -> (Option<&str>, &str) {
    match path.rsplit_once('/') {
        Some((folder, name)) => (Some(folder), name),
        None => (None, path),
    }
}
