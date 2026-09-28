use std::path::PathBuf;

use crate::{blobs_dir, db::{committedfile::CommittedFile, diff::add_writes, file::{FileEntry, FileId}, filepath::FilePath}, delete_file_entry, get_workspace, open_db, open_workspace_db, workspace::manytomany::pendingfile::{PendingFile, PendingFileType}, workspace_absolute_path, write_file_entry};

pub async fn undo(workspace_dir: PathBuf) -> Result<(), anyhow::Error>{
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let mut db = open_db(&workspace_dir).await?;
    let blobs_dir = blobs_dir(&workspace_dir);

    let mut pending_files = get_workspace(&mut workspace_db).await?.pending_files().exec(&mut workspace_db).await?;
    pending_files.sort_by(|a, b| b.path.cmp(&a.path));

    for pending_file in pending_files {
        if !pending_file.selected { continue; }

        let current_path = workspace_absolute_path(&workspace_dir, &pending_file.path);

        match &pending_file.pending_file_type {
            PendingFileType::Add => {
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
                let entry = get_committed_entry(&mut db, delete_file_id).await?;
                let mut write = vec![];
                add_writes(&mut db, &mut write, pending_file.path.clone(), delete_file_id, entry).await?;
                for (path, entry) in write {
                    write_file_entry(workspace_absolute_path(&workspace_dir, &path), blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Renamed { renamed_file_id } => {
                move_back(&mut db, &workspace_dir, current_path, renamed_file_id).await?;
            },
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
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
}}
