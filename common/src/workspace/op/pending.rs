use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}};

use fastcdc::v2020::StreamCDC;
use path_slash::PathBufExt;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::Commit, committedfile::CommittedFile, diff::find_diffs, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, repository::{Repository, RepositoryId}}, get_workspace, open_db, open_workspace_db, paths::{workspace_absolute_path, workspace_relative_path, workspace_relative_pending_path}, workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedPath}, workspace::WorkspaceId}};

use super::{addfile::add_file, changefile::change_file, deletefile::delete_file, refreshignored::remove_ignored_pending};

pub async fn update_pending_file_to_be_committed(workspace_dir: &PathBuf, to_be_committed: bool, path: String) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    PendingFile::update_by_path(path).to_be_committed(to_be_committed).exec(&mut workspace_db).await?;

    Ok(())
}

pub async fn update_pending_files_to_be_committed(workspace_dir: &PathBuf, to_be_committed: bool, paths: Vec<String>) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let mut tx = workspace_db.transaction().await?;
    for path in paths {
        PendingFile::update_by_path(path).to_be_committed(to_be_committed).exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}

pub const MTIME_MARGIN: jiff::SignedDuration = jiff::SignedDuration::from_secs(2);

// Records what the pending changes don't already describe: each committed file or folder is looked for where the
// pending changes put it (through pending renames), pending rows that no longer fit what's on disk are redone, and
// what's on disk and in neither is added.
pub async fn refresh_pending(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let working_commit = match workspace.working_parent {
        Parent::Branch(branch_id) => branch_id.get_parent_commit(&mut db).await?,
        Parent::Commit(commit_id) => Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await?,
    };

    let merged_files = workspace.merged_files();
    let mut committed = vec![];
    if let Some(commit) = &working_commit {
        let mut decendents = vec![];
        Ancestry::get_decendents(&mut db, &commit.root_file_id, &mut decendents).await?;
        for ancestry in decendents {
            committed.push((ancestry.file_path().exec(&mut db).await?.path, ancestry.child_file_id));
        }
    }
    // Each folder before what's in it
    committed.sort_by(|(path, _), (other_path, _)| path.cmp(other_path));
    let merged_paths = merged_files.iter().filter(|merged_file| merged_file.entry.is_some()).map(|merged_file| merged_file.path.clone()).collect::<HashSet<_>>();

    // Tracked: where each committed item is now, where it was before its own rename or delete, and what the merge wrote
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let mut tracked = merged_paths.clone();
    for item in committed_items(&committed, merged_files, &pending_files) {
        tracked.insert(item.working_path);
        tracked.insert(item.position);
    }
    let mut ignore = Ignore::new(workspace_dir);
    let mut disk_paths = HashSet::new();
    collect_all_children(&mut disk_paths, &mut ignore, &tracked, workspace_dir, workspace_dir, false)?;
    remove_ignored_pending(&mut workspace_db, &mut ignore, pending_files).await?;

    // What the pending changes have somewhere that's gone from disk is deleted there, renames and adds included
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let expected = expected_paths(&committed, merged_files, &merged_paths, &pending_files);
    let missing = expected.difference(&disk_paths).map(String::as_str).collect::<HashSet<_>>();
    for path in &missing {
        if PendingFile::parent_paths(path).any(|parent_path| missing.contains(parent_path)) { continue; }
        delete_file(workspace_dir, &workspace_absolute_path(workspace_dir, &path.to_string())).await?;
    }

    // A deleted item that's back is compared with what's committed, keeping whether it's to be committed
    let mut back = HashMap::new();
    for pending_file in workspace.pending_files().exec(&mut workspace_db).await? {
        if matches!(pending_file.pending_file_type, PendingFileType::Delete { .. }) && disk_paths.contains(&pending_file.path) {
            back.insert(pending_file.path.clone(), pending_file.to_be_committed);
            pending_file.delete().exec(&mut workspace_db).await?;
        }
    }

    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let expected = expected_paths(&committed, merged_files, &merged_paths, &pending_files);
    let added = disk_paths.difference(&expected).map(String::as_str).collect::<HashSet<_>>();
    for path in &added {
        if PendingFile::parent_paths(path).any(|parent_path| added.contains(parent_path)) { continue; }
        add_file(workspace_dir, &workspace_absolute_path(workspace_dir, &path.to_string()), path.to_string()).await?;
    }

    let Some(commit) = &working_commit else { return Ok(()); };
    let blob_size = Repository::get_by_repository_id(&mut db, RepositoryId::default()).await?.blob_size;
    let unchanged_until = commit.creation_time.min(workspace.files_matched_at) - MTIME_MARGIN;
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let pending_by_path = pending_files.iter().map(|pending_file| (pending_file.path.as_str(), pending_file)).collect::<HashMap<_, _>>();

    // An add that's now the other kind
    for pending_file in &pending_files {
        if !matches!(pending_file.pending_file_type, PendingFileType::Add) || !disk_paths.contains(&pending_file.path) { continue; }
        let is_dir = workspace_absolute_path(workspace_dir, &pending_file.path).is_dir();
        if pending_file.is_dir != is_dir {
            pending_file.clone().update().is_dir(is_dir).exec(&mut workspace_db).await?;
        }
    }

    // What the merge wrote, as it wrote it
    for path in merged_paths.intersection(&disk_paths) {
        let MergedPath::Merged(merged_file) = MergedFile::get(merged_files, path) else { continue; };
        let absolute_path = workspace_absolute_path(workspace_dir, path);
        let is_dir = absolute_path.is_dir();
        let is_changed = match &merged_file.entry {
            Some(FileEntry::File(blob_ids)) => is_dir || get_blob_ids(&absolute_path, &blob_size)? != *blob_ids,
            Some(FileEntry::Directory) => !is_dir,
            None => true,
        };
        if is_changed {
            change_file(workspace_dir, &absolute_path).await?;
        }
    }

    // Each committed item where it is now, against what's pending there
    for item in committed_items(&committed, merged_files, &pending_files) {
        if merged_paths.contains(&item.working_path) || !disk_paths.contains(&item.working_path) { continue; }
        let pending_file = pending_by_path.get(item.working_path.as_str()).copied();
        let (renamed, changed_to_dir) = match pending_file.map(|pending_file| &pending_file.pending_file_type) {
            None => (false, None),
            Some(PendingFileType::Renamed { .. }) => (true, None),
            Some(PendingFileType::RenamedAndChanged { .. }) => (true, pending_file.map(|pending_file| pending_file.is_dir)),
            Some(PendingFileType::Changed { .. }) => (false, pending_file.map(|pending_file| pending_file.is_dir)),
            // Deleted, or rows that don't fit
            Some(PendingFileType::Add | PendingFileType::Delete { .. }) => continue,
        };

        let absolute_path = workspace_absolute_path(workspace_dir, &item.working_path);
        let meta = fs::metadata(&absolute_path)?;
        let is_dir = meta.is_dir();
        let entry = CommittedFile::get_by_file_id(&mut db, &item.file_id).await?.entry.0;
        let is_changed = match (changed_to_dir, &entry) {
            // A change recorded as what's there now stands. A folder that's still a folder isn't changed.
            (Some(changed_to_dir), _) if changed_to_dir == is_dir && !(is_dir && entry.is_dir()) => true,
            (_, FileEntry::Directory) => !is_dir,
            (_, FileEntry::File(blob_ids)) => {
                // Written since the change, or since it was deleted, whatever its time says
                let is_rewritten = changed_to_dir.is_some() || back.contains_key(&item.working_path);
                is_dir || ((is_rewritten || jiff::Timestamp::try_from(meta.modified()?)? > unchanged_until) && get_blob_ids(&absolute_path, &blob_size)? != *blob_ids)
            },
        };

        let file_id = item.file_id;
        let pending_file_type = match (renamed, is_changed) {
            (true, true) => Some(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id }),
            (true, false) => Some(PendingFileType::Renamed { renamed_file_id: file_id }),
            (false, true) => Some(PendingFileType::Changed { changed_file_id: file_id }),
            (false, false) => None,
        };
        match (pending_file_type, pending_file) {
            (None, None) => {},
            (None, Some(pending_file)) => pending_file.clone().delete().exec(&mut workspace_db).await?,
            (Some(pending_file_type), Some(pending_file)) if pending_file.pending_file_type == pending_file_type && pending_file.is_dir == is_dir => {},
            (Some(pending_file_type), pending_file) => {
                let to_be_committed = pending_file.map(|pending_file| pending_file.to_be_committed)
                    .or_else(|| back.get(&item.working_path).copied())
                    .unwrap_or(true);
                PendingFile::upsert_by_path(item.working_path.clone())
                    .pending_file_type(pending_file_type)
                    .is_dir(is_dir)
                    .to_be_committed(to_be_committed)
                    .workspace_id(WorkspaceId::default())
                    .exec(&mut workspace_db)
                    .await?;
            },
        }
    }

    Ok(())
}

// A committed file or folder, and where it is in the workspace now
struct CommittedItem {
    file_id: FileId,
    // Under its folder's working path, with its own name or the one its pending rename gives
    working_path: String,
    // The same without its own rename, which is where a delete of it is
    position: String,
}

// Each committed item (`committed` sorted by path) that the merge didn't delete, through the pending renames
fn committed_items(committed: &[(String, FileId)], merged_files: &[MergedFile], pending_files: &[PendingFile]) -> Vec<CommittedItem> {
    let name = |path: &str| path.rsplit_once('/').map_or(path, |(_, name)| name).to_string();
    let renamed_to = pending_files.iter().filter_map(|pending_file| match pending_file.pending_file_type {
        PendingFileType::Renamed { renamed_file_id: file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id } => Some((file_id, name(&pending_file.path))),
        _ => None,
    }).collect::<HashMap<_, _>>();

    let mut working = HashMap::<&str, String>::new();
    let mut items = vec![];
    for (committed_path, file_id) in committed {
        let folder = match committed_path.rsplit_once('/') {
            Some((folder, _)) => format!("{}/", working.get(folder).map_or(folder, String::as_str)),
            None => String::new(),
        };
        let position = format!("{folder}{}", name(committed_path));
        let working_path = match renamed_to.get(file_id) {
            Some(new_name) => format!("{folder}{new_name}"),
            None => position.clone(),
        };
        working.insert(committed_path, working_path.clone());
        if matches!(MergedFile::get(merged_files, &working_path), MergedPath::Merged(MergedFile { entry: None, .. }) | MergedPath::InDeletedFolder) { continue; }
        items.push(CommittedItem { file_id: *file_id, working_path, position });
    }
    items
}

// What the pending changes, on top of what's committed and merged, put on disk
fn expected_paths(committed: &[(String, FileId)], merged_files: &[MergedFile], merged_paths: &HashSet<String>, pending_files: &[PendingFile]) -> HashSet<String> {
    let deleted = pending_files.iter().filter_map(|pending_file| match pending_file.pending_file_type {
        PendingFileType::Delete { delete_file_id } => Some(delete_file_id),
        _ => None,
    }).collect::<HashSet<_>>();
    committed_items(committed, merged_files, pending_files).into_iter()
        .filter(|item| !deleted.contains(&item.file_id))
        .map(|item| item.working_path)
        .chain(merged_paths.iter().cloned())
        .chain(pending_files.iter().filter(|pending_file| matches!(pending_file.pending_file_type, PendingFileType::Add)).map(|pending_file| pending_file.path.clone()))
        .collect()
}

// Rebuilds the pending changes after the working parent moved without the files on disk changing, e.g.
// because its commit was deleted on the server. The files were in step with the tree at `old_root` plus
// the pending changes, so only paths that differ between that tree and the new one, or that were pending,
// can have changed. Those are compared by content, since modification times say nothing about the new
// working parent.
pub async fn rebuild_pending(workspace_dir: &PathBuf, old_root: Option<FileId>) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;
    let blob_size = Repository::get_by_repository_id(&mut db, RepositoryId::default()).await?.blob_size;
    let new_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    let old_pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let renames = PendingFile::renames(&old_pending_files);
    let mut paths = HashSet::new();
    // Each rename's committed path and new path
    let mut renamed = vec![];
    for pending_file in &old_pending_files {
        paths.insert(pending_file.path.clone());
        if let PendingFileType::Renamed { renamed_file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id } = &pending_file.pending_file_type {
            paths.insert(PendingFile::renamed_from(&mut db, &pending_file.path, renamed_file_id).await?);
            renamed.push((PendingFile::unrename(&mut db, &pending_file.path, &renames).await?, pending_file.path.clone()));
        }
    }
    // What the new tree has and the old one doesn't comes with everything under it, and what the old one has and the
    // new one doesn't as its topmost path, which `add_file` takes with everything under it
    let (mut delete, mut write) = (vec![], vec![]);
    find_diffs(&mut db, &mut delete, &mut write, old_root, new_root.as_ref().map(|root| root.child_file_id)).await?;
    paths.extend(delete);
    paths.extend(write.into_iter().map(|(path, _)| path));

    // Starts over, so renames come back as a delete and an add
    let mut tx = workspace_db.transaction().await?;
    for pending_file in &old_pending_files {
        PendingFile::filter_by_path(&pending_file.path).delete().exec(&mut tx).await?;
    }
    tx.commit().await?;

    let mut added = HashSet::new();
    let mut deleted = HashSet::new();
    let mut changed = vec![];
    for path in paths {
        let absolute_path = workspace_absolute_path(workspace_dir, &path);
        let committed = match &new_root {
            Some(new_root) => Ancestry::get_at_path(&mut db, new_root, &path).await?,
            None => None,
        };
        match (exists(&absolute_path)?, committed) {
            (true, None) => { added.insert(path); },
            (false, Some(_)) => { deleted.insert(path); },
            (true, Some(ancestry)) => {
                let is_changed = match ancestry.committed_file().exec(&mut db).await?.entry.0 {
                    FileEntry::Directory => !absolute_path.is_dir(),
                    FileEntry::File(blob_ids) => absolute_path.is_dir() || get_blob_ids(&absolute_path, &blob_size)? != blob_ids,
                };
                if is_changed { changed.push(absolute_path); }
            },
            (false, None) => {},
        }
    }

    // Adding or deleting a folder takes everything under it too
    for path in &added {
        if PendingFile::parent_paths(path).any(|parent_path| added.contains(parent_path)) { continue; }
        add_file(workspace_dir, &workspace_absolute_path(workspace_dir, path), path.clone()).await?;
    }
    for path in &deleted {
        if PendingFile::parent_paths(path).any(|parent_path| deleted.contains(parent_path)) { continue; }
        delete_file(workspace_dir, &workspace_absolute_path(workspace_dir, path)).await?;
    }
    for absolute_path in changed {
        change_file(workspace_dir, &absolute_path).await?;
    }

    // Paths that were already pending keep whether they're to be committed, and others take it from the nearest folder
    // above them that was. What comes back at a rename's committed path (its delete) takes it from the same path under
    // its new one (its add), so a commit takes both halves of the rename or neither.
    let old_to_be_committed = old_pending_files.iter().map(|pending_file| (pending_file.path.as_str(), pending_file.to_be_committed)).collect::<HashMap<_, _>>();
    let to_be_committed_at = |path: &str| std::iter::once(path)
        .chain(PendingFile::parent_paths(path))
        .find_map(|path| old_to_be_committed.get(path).copied())
        .unwrap_or(true);
    for mut pending_file in workspace.pending_files().exec(&mut workspace_db).await? {
        let path = pending_file.path.as_str();
        let innermost_rename = renamed.iter()
            .filter(|(committed_path, _)| path.strip_prefix(committed_path.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
            .max_by_key(|(committed_path, _)| committed_path.len());
        let to_be_committed = match innermost_rename {
            Some((committed_path, renamed_path)) if !old_to_be_committed.contains_key(path) => to_be_committed_at(&format!("{renamed_path}{}", &path[committed_path.len()..])),
            _ => to_be_committed_at(path),
        };
        if pending_file.to_be_committed == to_be_committed { continue; }
        pending_file.update().to_be_committed(to_be_committed).exec(&mut workspace_db).await?;
    }

    Ok(())
}

// Whether something is at `path`. A path under a file isn't there, which `try_exists` gives as an error on Unix.
fn exists(path: &Path) -> Result<bool, std::io::Error> {
    match path.try_exists() {
        Err(err) if err.kind() == std::io::ErrorKind::NotADirectory => Ok(false),
        result => result,
    }
}

// The blobs a commit would split the file into
fn get_blob_ids(path: &PathBuf, blob_size: &BlobSize) -> Result<Vec<BlobId>, anyhow::Error> {
    let source = fs::File::open(path)?;
    StreamCDC::new(source, blob_size.min.try_into()?, blob_size.average.try_into()?, blob_size.max.try_into()?)
        .map(|chunk| Ok(BlobId::new(&chunk?.data)))
        .collect()
}

pub(crate) fn snapshot_entry(path: &PathBuf, blob_size: &BlobSize, blobs_dir: &Path) -> Result<Option<FileEntry>, anyhow::Error> {
    if !path.try_exists()? { return Ok(None); }
    if path.is_dir() { return Ok(Some(FileEntry::Directory)); }

    let source = fs::File::open(path)?;
    let blob_ids = StreamCDC::new(source, blob_size.min.try_into()?, blob_size.average.try_into()?, blob_size.max.try_into()?)
        .map(|chunk| {
            let data = chunk?.data;
            let blob = Blob { blob_id: BlobId::new(&data), bytes: data };
            blob.write_if_new(blobs_dir)?;
            Ok(blob.blob_id)
        })
        .collect::<Result<_, anyhow::Error>>()?;
    Ok(Some(FileEntry::File(blob_ids)))
}

// Leaves out what's ignored and not tracked, without looking inside ignored folders for more than what's tracked there.
// A name that isn't valid UTF-8, or that no commit can have, can't be pending, so it's an error unless it's ignored.
fn collect_all_children(set: &mut HashSet<String>, ignore: &mut Ignore, tracked: &HashSet<String>, root_path: &PathBuf, current_path: &PathBuf, in_ignored_folder: bool) -> Result<(), anyhow::Error> {
    for entry in fs::read_dir(current_path)? {
        let path = entry?.path();
        let is_dir = path.is_dir();
        let relative_path = match workspace_relative_pending_path(root_path, &path) {
            Ok(relative_path) => relative_path,
            Err(_) if in_ignored_folder || ignore.matches(&workspace_relative_path(root_path, &path)?.to_slash_lossy(), is_dir) => continue,
            Err(err) => return Err(err),
        };

        let is_ignored = in_ignored_folder || ignore.matches(&relative_path, is_dir);
        if is_ignored && !tracked.contains(&relative_path) { continue; }

        if is_dir {
            collect_all_children(set, ignore, tracked, root_path, &path, is_ignored)?;
        }
        set.insert(relative_path);
    }

    Ok(())
}

#[cfg(test)]
#[path = "../../../../test/common/unit/workspace/op/pending.rs"]
mod tests;
