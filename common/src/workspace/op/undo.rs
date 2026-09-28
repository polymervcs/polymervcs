use std::{collections::HashSet, path::PathBuf};

use crate::{blobs_dir, db::{committedfile::CommittedFile, diff::add_writes, file::{FileEntry, FileId}, filepath::FilePath, manytomany::ancestry::Ancestry}, delete_file_entry, get_workspace, open_db, open_workspace_db, workspace::manytomany::pendingfile::{PendingFile, PendingFileType}, workspace_absolute_path, write_file_entry};

pub async fn undo(workspace_dir: PathBuf) -> Result<(), anyhow::Error>{
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let mut db = open_db(&workspace_dir).await?;
    let blobs_dir = blobs_dir(&workspace_dir);

    let workspace = get_workspace(&mut workspace_db).await?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    // Unselected pending files are left alone, including when they're inside a folder being undone
    let (mut pending_files, kept_paths) = PendingFile::select_for_undo(workspace.pending_files().exec(&mut workspace_db).await?);
    let folders_with_kept = kept_paths.iter().flat_map(|path| PendingFile::parent_paths(path)).collect::<HashSet<_>>();

    // Everything in a folder comes before the folder itself
    pending_files.sort_by(|a, b| b.path.cmp(&a.path));

    for pending_file in pending_files {
        let current_path = workspace_absolute_path(&workspace_dir, &pending_file.path);

        match &pending_file.pending_file_type {
            PendingFileType::Add => {
                // Removing the folder would remove the unselected files in it too, so it stays pending
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }

                if current_path.try_exists()? {
                    delete_file_entry(current_path).await?;
                }

                for descendant in PendingFile::get_descendants(&mut workspace_db, &pending_file.path).await? {
                    descendant.delete().exec(&mut workspace_db).await?;
                }
            },
            PendingFileType::Changed { changed_file_id } => {
                let entry = get_committed_entry(&mut db, changed_file_id).await?;
                write_file_entry(current_path, blobs_dir.clone(), entry).await?;
            },
            PendingFileType::Delete { delete_file_id } => {
                // An earlier commit of only some pending files may have committed something in this folder since
                // it was deleted, giving it a new file_id, so restore what the working commit has there now.
                let file_id = match &working_root {
                    Some(working_root) => Ancestry::get_at_path(&mut db, working_root, &pending_file.path).await?.map_or(*delete_file_id, |ancestry| ancestry.child_file_id),
                    None => *delete_file_id,
                };
                let entry = get_committed_entry(&mut db, &file_id).await?;
                let mut write = vec![];
                add_writes(&mut db, &mut write, pending_file.path.clone(), &file_id, entry).await?;
                for (path, entry) in write {
                    // Unselected deletes inside the folder stay deleted
                    if kept_paths.contains(&path) || PendingFile::parent_paths(&path).any(|parent_path| kept_paths.contains(parent_path)) { continue; }
                    write_file_entry(workspace_absolute_path(&workspace_dir, &path), blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Renamed { renamed_file_id } => {
                // Moving the folder back would move the unselected files in it too, so it stays pending
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }
                move_back(&mut db, &workspace_dir, current_path, renamed_file_id).await?;
            },
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }
                let prev_path = move_back(&mut db, &workspace_dir, current_path, renamed_and_changed_file_id).await?;
                let entry = get_committed_entry(&mut db, renamed_and_changed_file_id).await?;
                write_file_entry(prev_path, blobs_dir.clone(), entry).await?;
            },
        }

        pending_file.delete().exec(&mut workspace_db).await?;
    }

    Ok(())
}

async fn get_committed_entry(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FileEntry, anyhow::Error> {
    let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("CommittedFile with {:?} not found", file_id));
    };
    Ok(committed_file.entry.0)
}

async fn move_back(db: &mut dyn toasty::Executor, workspace_dir: &PathBuf, current_path: PathBuf, file_id: &FileId) -> Result<PathBuf, anyhow::Error> {
    let prev_path = workspace_absolute_path(workspace_dir, &FilePath::get_or_err(db, file_id).await?.path);
    if let Some(parent) = prev_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::rename(current_path, &prev_path).await?;
    Ok(prev_path)
}
