use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}};

use fastcdc::v2020::StreamCDC;
use path_slash::PathBufExt;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::Commit, committedfile::CommittedFile, diff::find_diffs, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, repository::{Repository, RepositoryId}}, get_workspace, open_db, open_workspace_db, paths::workspace_absolute_path, workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedPath}}};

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

pub async fn refresh_pending(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let working_commit = match workspace.working_parent {
        Parent::Branch(branch_id) => branch_id.get_parent_commit(&mut db).await?,
        Parent::Commit(commit_id) => Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await?,
    };

    let merged_files = workspace.merged_files();
    let mut committed_paths = HashSet::new();
    let mut committed_file_ids = HashMap::new();
    if let Some(commit) = &working_commit {
        let mut decendents = vec![];
        Ancestry::get_decendents(&mut db, &commit.root_file_id, &mut decendents).await?;
        for ancestry in decendents {
            let path = ancestry.file_path().exec(&mut db).await?;
            match MergedFile::get(merged_files, &path.path) {
                MergedPath::Merged(MergedFile { entry: None, .. }) | MergedPath::InDeletedFolder => continue,
                MergedPath::Merged(_) | MergedPath::Unmerged => {
                    committed_file_ids.insert(PathBuf::from(&path.path), ancestry.child_file_id);
                    committed_paths.insert(PathBuf::from(path.path))
                },
            };
        }
    }
    committed_paths.extend(merged_files.iter().filter(|merged_file| merged_file.entry.is_some()).map(|merged_file| PathBuf::from(&merged_file.path)));

    let mut ignore = Ignore::new(workspace_dir);
    let mut disk_paths = HashSet::new();
    collect_all_children(&mut disk_paths, &mut ignore, &committed_paths, workspace_dir, workspace_dir, false)?;
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    remove_ignored_pending(&mut workspace_db, &mut ignore, pending_files).await?;

    let added: HashSet<PathBuf> = disk_paths.difference(&committed_paths).cloned().collect();
    for path in &added {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && added.contains(parent)
        {
            continue;
        }

        let relative_path = path.to_slash_lossy().to_string();
        let absolute_path = workspace_absolute_path(workspace_dir, &relative_path);
        add_file(workspace_dir, &absolute_path, relative_path).await?;
    }

    for path in committed_paths.difference(&disk_paths) {
        let absolute_path = workspace_absolute_path(workspace_dir, &path.to_slash_lossy().to_string());
        delete_file(workspace_dir, &absolute_path).await?;
    }

    if let Some(commit) = &working_commit {
        let blob_size = Repository::get_by_repository_id(&mut db, RepositoryId::default()).await?.blob_size;
        let unchanged_until = commit.creation_time.min(workspace.files_matched_at) - MTIME_MARGIN;
        for path in disk_paths.intersection(&committed_paths) {
            let relative_path = path.to_slash_lossy().to_string();
            let absolute_path = workspace_absolute_path(workspace_dir, &relative_path);
            let meta = fs::metadata(&absolute_path)?;

            let is_changed = match MergedFile::get(merged_files, &relative_path) {
                MergedPath::Merged(MergedFile { entry: Some(FileEntry::File(blob_ids)), .. }) => meta.is_dir() || get_blob_ids(&absolute_path, &blob_size)? != *blob_ids,
                MergedPath::Merged(MergedFile { entry: Some(FileEntry::Directory), .. }) => !meta.is_dir(),
                MergedPath::Merged(_) => true,
                MergedPath::InDeletedFolder | MergedPath::Unmerged => {
                    let modified_time = jiff::Timestamp::try_from(meta.modified()?)?;
                    match committed_file_ids.get(path) {
                        Some(file_id) => match CommittedFile::get_by_file_id(&mut db, file_id).await?.entry.0 {
                            FileEntry::File(blob_ids) => meta.is_dir() || (modified_time > unchanged_until && get_blob_ids(&absolute_path, &blob_size)? != blob_ids),
                            FileEntry::Directory => !meta.is_dir(),
                        },
                        None => !meta.is_dir() && modified_time > unchanged_until,
                    }
                },
            };
            if is_changed {
                change_file(workspace_dir, &absolute_path).await?;
            }
        }
    }

    Ok(())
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

// Leaves out what's ignored and not tracked, without looking inside ignored folders for more than what's tracked there
fn collect_all_children(set: &mut HashSet<PathBuf>, ignore: &mut Ignore, committed_paths: &HashSet<PathBuf>, root_path: &PathBuf, current_path: &PathBuf, in_ignored_folder: bool) -> Result<(), anyhow::Error> {
    for entry in fs::read_dir(current_path)? {
        let path = entry?.path();
        let relative_path = path.strip_prefix(root_path).unwrap().to_path_buf();
        let is_dir = path.is_dir();

        let is_ignored = in_ignored_folder || ignore.matches(&relative_path.to_slash_lossy(), is_dir);
        if is_ignored && !committed_paths.contains(&relative_path) { continue; }

        if is_dir {
            collect_all_children(set, ignore, committed_paths, root_path, &path, is_ignored)?;
        }
        set.insert(relative_path);
    }

    Ok(())
}

#[cfg(test)]
#[path = "../../../../test/common/unit/workspace/op/pending.rs"]
mod tests;
