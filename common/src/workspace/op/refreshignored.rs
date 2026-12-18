use std::{collections::HashSet, fs, path::Path};

use crate::{db::manytomany::ancestry::Ancestry, get_workspace, open_db, open_workspace_db, paths::{RepoPath, workspace_absolute_path, workspace_relative_pending_path, workspace_repo_path_lossy}, workspace::{ignore::{Ignore, PVCS_IGNORE_FILE}, manytomany::pendingfile::{PendingFile, PendingFileType}}};

use super::addfile::add_file_inner;

// Brings the pending changes under `folder` (the root for the whole workspace) back in line with the ignore rules after
// they may have changed there, e.g. because a .pvcsignore was edited or the folder moved: untracked files that are
// ignored now are dropped, and ones that no longer are get added.
pub async fn refresh_ignored(workspace_dir: &Path, folder: &[String]) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;
    let mut ignore = Ignore::new(workspace_dir);

    let mut tx = workspace_db.transaction().await?;
    let pending_files = match folder.is_empty() {
        true => workspace.pending_files().exec(&mut tx).await?,
        false => PendingFile::get_descendants(&mut tx, folder).await?,
    };
    let pending_paths = remove_ignored_pending(&mut tx, &mut ignore, pending_files).await?;

    let absolute_folder = workspace_absolute_path(workspace_dir, folder);
    // A folder that isn't tracked or pending itself (as one a deleted folder leaves, holding files that were ignored) is
    // new, so it's added with what's in it, rather than only what's in it
    let folder_path = RepoPath::from(folder);
    if !folder.is_empty() && absolute_folder.is_dir() && !ignore.is_ignored(folder, true)
        && PendingFile::filter_by_path(&folder_path).first().exec(&mut tx).await?.is_none()
        && PendingFile::base_file_id(&mut tx, &mut db, working_root.as_ref(), workspace.merged_files(), &folder_path).await?.is_none()
    {
        add_file_inner(&mut tx, &mut db, workspace_dir, working_root.as_ref(), workspace.merged_files(), &mut ignore, absolute_folder, folder_path, false, false).await?;
        tx.commit().await?;
        return Ok(());
    }

    let mut folders = match absolute_folder.is_dir() && (folder.is_empty() || !ignore.is_ignored(folder, true)) {
        true => vec![absolute_folder],
        false => vec![],
    };
    while let Some(dir) = folders.pop() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let is_dir = path.is_dir();
            // A name that isn't valid UTF-8, or that no commit can have, can't be pending, so it's an error unless it's ignored
            let relative_path = match workspace_relative_pending_path(workspace_dir, &path) {
                Ok(relative_path) => relative_path,
                Err(_) if ignore.matches(&workspace_repo_path_lossy(workspace_dir, &path)?, is_dir) => continue,
                Err(err) => return Err(err),
            };
            if pending_paths.contains(&relative_path) {
                // A tracked folder can be pending though it's ignored, but nothing untracked under it can be added
                if is_dir && !ignore.matches(&relative_path, true) { folders.push(path); }
                continue;
            }
            // Nothing under an ignored folder can be re-included, and what's tracked there doesn't need adding
            if ignore.matches(&relative_path, is_dir) { continue; }
            match PendingFile::base_file_id(&mut tx, &mut db, working_root.as_ref(), workspace.merged_files(), &relative_path).await? {
                None => add_file_inner(&mut tx, &mut db, workspace_dir, working_root.as_ref(), workspace.merged_files(), &mut ignore, path, relative_path, false, false).await?,
                Some(_) if is_dir => folders.push(path),
                Some(_) => {},
            }
        }
    }
    tx.commit().await?;

    Ok(())
}

// The folder whose ignore rules change when `path` is written or deleted, if it's a .pvcsignore. In any case: only a
// .pvcsignore holds rules, but where file systems ignore case (as they usually do on Windows and macOS), renaming one
// to .PVCSIGNORE takes them away, and a watcher may only report the new name. Otherwise it's a refresh that changes
// nothing.
#[must_use]
pub fn ignore_rules_folder(path: &[String]) -> Option<RepoPath> {
    let (name, folder) = path.split_last()?;
    name.eq_ignore_ascii_case(PVCS_IGNORE_FILE).then(|| RepoPath::from(folder))
}

// Refreshes each of `folders` that isn't inside another
pub(crate) async fn refresh_ignored_folders(workspace_dir: &Path, mut folders: Vec<RepoPath>) -> Result<(), anyhow::Error> {
    folders.sort();
    folders.dedup();
    for folder in &folders {
        let in_another = folder.parent_paths().chain((!folder.is_root()).then_some(&[][..])).any(|parent| folders.iter().any(|other| other == parent));
        if !in_another {
            refresh_ignored(workspace_dir, folder).await?;
        }
    }

    Ok(())
}

// Drops the pending adds of what's ignored, apart from folders holding something tracked, which that can't be
// committed without. Gives back the paths still pending.
pub(crate) async fn remove_ignored_pending(workspace_db: &mut dyn toasty::Executor, ignore: &mut Ignore, pending_files: Vec<PendingFile>) -> Result<HashSet<RepoPath>, anyhow::Error> {
    let holding_tracked = pending_files.iter()
        .filter(|pending_file| !matches!(pending_file.pending_file_type, PendingFileType::Add))
        .flat_map(|pending_file| pending_file.path.parent_paths().map(RepoPath::from))
        .collect::<HashSet<_>>();

    let mut pending_paths = HashSet::new();
    for pending_file in pending_files {
        let is_add = matches!(pending_file.pending_file_type, PendingFileType::Add);
        if is_add && !holding_tracked.contains(&pending_file.path) && ignore.is_ignored(&pending_file.path, pending_file.is_dir) {
            pending_file.delete().exec(workspace_db).await?;
            continue;
        }
        pending_paths.insert(pending_file.path);
    }

    Ok(pending_paths)
}

#[cfg(test)]
#[path = "../../../../test/common/unit/workspace/op/refreshignored.rs"]
mod tests;
