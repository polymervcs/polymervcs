use std::{cmp::Reverse, collections::HashSet, path::{Path, PathBuf}};

use crate::{db::{committedfile::CommittedFile, diff::add_writes, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry}, get_workspace, open_db, open_workspace_db, paths::{RepoPath, blobs_dir, delete_file_entry, delete_file_entry_except_ignored, parent_paths, path_key, rename, root_dir, workspace_absolute_path, write_file_entry}, workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedFileType, MergedPath}, op::refreshignored::{ignore_rules_folder, refresh_ignored_folders}}};

pub async fn undo(workspace_dir: PathBuf) -> Result<(), anyhow::Error>{
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let mut db = open_db(&workspace_dir).await?;
    let blobs_dir = blobs_dir(&workspace_dir);

    let workspace = get_workspace(&mut workspace_db).await?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    let (mut pending_files, kept_paths) = PendingFile::select_for_undo(workspace.pending_files().exec(&mut workspace_db).await?);
    let merged_files = workspace.merged_files();
    let folders_with_kept = kept_paths.iter().flat_map(|path| path.parent_paths()).collect::<HashSet<_>>();

    // Innermost first, so what's in a folder is undone before the folder. Paths with one `path_key` are one path where
    // file systems ignore case (as they usually do on Windows and macOS) or Unicode normalization (macOS), so they're
    // undone together, and what takes something away from its path (an add, a rename) goes first: a delete or a
    // change undone first would write into what's then taken away.
    pending_files.sort_by_cached_key(|pending_file| {
        let writes_in_place = matches!(pending_file.pending_file_type, PendingFileType::Delete { .. } | PendingFileType::Changed { .. });
        (Reverse(path_key(&pending_file.path)), writes_in_place, Reverse(pending_file.path.clone()))
    });
    // The renames that are undone, which move what's in them back
    let undone_renames = PendingFile::renames(pending_files.iter().filter(|pending_file| !folders_with_kept.contains(pending_file.path.names())));

    // A folder replaced by a file: the file goes first, so what was in the folder can be put back in it
    for pending_file in &pending_files {
        let entry = match &pending_file.pending_file_type {
            PendingFileType::Changed { changed_file_id } => changed_entry(&mut db, merged_files, &pending_file.path, changed_file_id).await?,
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } if !folders_with_kept.contains(pending_file.path.names()) => {
                get_committed_entry(&mut db, renamed_and_changed_file_id).await?
            },
            _ => continue,
        };
        let current_path = workspace_absolute_path(&workspace_dir, &pending_file.path);
        let is_non_folder = std::fs::symlink_metadata(&current_path).is_ok_and(|metadata| !metadata.is_dir());
        if is_non_folder && entry.is_dir() {
            delete_file_entry(current_path).await?;
        }
    }

    // Added files are moved aside rather than deleted, until the ignore rules are as the undo leaves them: a file they
    // ignore then was there before it was pending (it was added when an edit to a .pvcsignore, or a rename of a folder
    // it's in, stopped it being ignored), so it goes back. The folder is only deleted once the undo is done, so if it
    // fails partway through, nothing in it is lost.
    let stash_dir = tempfile::Builder::new().prefix("undo-").tempdir_in(root_dir(&workspace_dir))?.keep();
    let mut stashed = vec![];

    let mut ignore = Ignore::new(&workspace_dir);
    let mut ignore_rules_folders = vec![];
    for pending_file in pending_files {
        ignore_rules_folders.extend(ignore_rules_folder(&pending_file.path));
        let current_path = workspace_absolute_path(&workspace_dir, &pending_file.path);

        match &pending_file.pending_file_type {
            PendingFileType::Add => {
                if folders_with_kept.contains(pending_file.path.names()) { continue; }

                match std::fs::symlink_metadata(&current_path) {
                    // Ignored files were never pending, so they stay
                    // What's pending in it is undone first, so all that's left in it is untracked
                    Ok(metadata) if metadata.is_dir() => delete_file_entry_except_ignored(&workspace_dir, &mut ignore, &pending_file.path, &HashSet::new())?,
                    Ok(_) => {
                        // Reads the rules that apply here before the file goes, as deleting a folder does, so an added
                        // .pvcsignore moved aside still decides what's kept in the added folder it's in
                        ignore.is_ignored(&pending_file.path, false);
                        let stash_path = stash_dir.join(stashed.len().to_string());
                        tokio::fs::rename(&current_path, &stash_path).await?;
                        stashed.push((stash_path, PendingFile::unrename(&mut db, &pending_file.path, &undone_renames).await?));
                    },
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {},
                    Err(err) => return Err(err.into()),
                }

                for descendant in PendingFile::get_descendants(&mut workspace_db, &pending_file.path).await? {
                    descendant.delete().exec(&mut workspace_db).await?;
                }

                for (path, entry) in base_writes(&mut db, &mut workspace_db, &working_root, merged_files, &pending_file.path, None).await? {
                    let absolute_path = workspace_absolute_path(&workspace_dir, &path);
                    if absolute_path.is_dir() && !entry.is_dir() {
                        delete_file_entry(absolute_path.clone()).await?;
                    }
                    write_file_entry(absolute_path, blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Changed { changed_file_id } => {
                let entry = changed_entry(&mut db, merged_files, &pending_file.path, changed_file_id).await?;
                // A file replaced by a folder
                if current_path.is_dir() && !entry.is_dir() {
                    delete_file_entry(current_path.clone()).await?;
                }
                write_file_entry(current_path, blobs_dir.clone(), entry).await?;
            },
            PendingFileType::Delete { delete_file_id } => {
                for (path, entry) in base_writes(&mut db, &mut workspace_db, &working_root, merged_files, &pending_file.path, Some(*delete_file_id)).await? {
                    if kept_paths.contains(&path) || path.parent_paths().any(|parent_path| kept_paths.contains(parent_path)) { continue; }
                    write_file_entry(workspace_absolute_path(&workspace_dir, &path), blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Renamed { renamed_file_id } => {
                if folders_with_kept.contains(pending_file.path.names()) { continue; }
                ignore_rules_folders.extend(ignore_rules_folder(&PendingFile::renamed_from(&mut db, &pending_file.path, renamed_file_id).await?));
                move_back(&mut db, &workspace_dir, &pending_file.path, renamed_file_id).await?;
            },
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                if folders_with_kept.contains(pending_file.path.names()) { continue; }
                let renamed_from = PendingFile::renamed_from(&mut db, &pending_file.path, renamed_and_changed_file_id).await?;
                ignore_rules_folders.extend(ignore_rules_folder(&renamed_from));
                let entry = get_committed_entry(&mut db, renamed_and_changed_file_id).await?;
                let prev_path = workspace_absolute_path(&workspace_dir, &renamed_from);
                // A file replaced by a folder
                if current_path.is_dir() && !entry.is_dir() {
                    delete_file_entry(current_path.clone()).await?;
                }
                // A folder replaced by a file was deleted above, and is there again if anything was put back in it
                if std::fs::symlink_metadata(&current_path).is_ok() {
                    rename(&current_path, &prev_path)?;
                }
                write_file_entry(prev_path, blobs_dir.clone(), entry).await?;
            },
        }

        pending_file.delete().exec(&mut workspace_db).await?;
    }

    let mut ignore = Ignore::new(&workspace_dir);
    for (stash_path, path) in stashed {
        if ignore.is_ignored(&path, false) && can_be_put_back(&workspace_dir, &path)? {
            let absolute_path = workspace_absolute_path(&workspace_dir, &path);
            if let Some(parent) = absolute_path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::rename(stash_path, absolute_path).await?;
        }
    }
    tokio::fs::remove_dir_all(stash_dir).await?;

    refresh_ignored_folders(&workspace_dir, ignore_rules_folders).await?;

    Ok(())
}

// Whether nothing is at `path` and nothing but folders is where the folders it's in are
fn can_be_put_back(workspace_dir: &Path, path: &[String]) -> Result<bool, anyhow::Error> {
    let mut paths = std::iter::once(path).chain(parent_paths(path)).collect::<Vec<_>>();
    // Outermost first, as looking under a file fails
    paths.reverse();
    for (i, check_path) in paths.iter().enumerate() {
        match std::fs::symlink_metadata(workspace_absolute_path(workspace_dir, check_path)) {
            Ok(metadata) if metadata.is_dir() && i + 1 < paths.len() => {},
            Ok(_) => return Ok(false),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(err) => return Err(err.into()),
        }
    }
    Ok(false)
}

async fn changed_entry(db: &mut dyn toasty::Executor, merged_files: &[MergedFile], path: &[String], changed_file_id: &FileId) -> Result<FileEntry, anyhow::Error> {
    match MergedFile::get(merged_files, path) {
        MergedPath::Merged(MergedFile { merged_file_type: MergedFileType::Add { entry, .. } | MergedFileType::Changed { entry, .. }, .. }) => Ok(entry.clone()),
        _ => get_committed_entry(db, changed_file_id).await,
    }
}

async fn base_writes(db: &mut dyn toasty::Executor, workspace_db: &mut dyn toasty::Executor, working_root: &Option<Ancestry>, merged_files: &[MergedFile], path: &RepoPath, file_id: Option<FileId>) -> Result<Vec<(RepoPath, FileEntry)>, anyhow::Error> {
    let mut write = vec![];
    if !matches!(MergedFile::get(merged_files, path), MergedPath::Merged(MergedFile { merged_file_type: MergedFileType::Add { .. }, .. })) {
        let committed_path = PendingFile::committed_path(workspace_db, db, path).await?;
        let file_id = match working_root {
            Some(working_root) => Ancestry::get_at_path(db, working_root, &committed_path).await?.map(|ancestry| ancestry.child_file_id).or(file_id),
            None => file_id,
        };
        if let Some(file_id) = file_id {
            let entry = get_committed_entry(db, &file_id).await?;
            add_writes(db, &mut write, committed_path.clone(), &file_id, entry).await?;
            write = write.into_iter()
                .map(|(write_path, entry)| match write_path.is_at_or_under(&committed_path) {
                    true => (write_path.moved(&committed_path, path), entry),
                    false => (write_path, entry),
                })
                .collect();
        }
    }

    write.retain(|(write_path, _)| matches!(MergedFile::get(merged_files, write_path), MergedPath::Unmerged));
    write.extend(MergedFile::writes_under(merged_files, path));
    Ok(write)
}

async fn get_committed_entry(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FileEntry, anyhow::Error> {
    let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("CommittedFile with {:?} not found", file_id));
    };
    Ok(committed_file.entry.0)
}

async fn move_back(db: &mut dyn toasty::Executor, workspace_dir: &Path, path: &[String], file_id: &FileId) -> Result<PathBuf, anyhow::Error> {
    let prev_path = workspace_absolute_path(workspace_dir, &PendingFile::renamed_from(db, path, file_id).await?);
    rename(&workspace_absolute_path(workspace_dir, path), &prev_path)?;
    Ok(prev_path)
}
