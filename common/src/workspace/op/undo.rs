
use std::path::PathBuf;

use crate::{blobs_dir, db::{committedfile::CommittedFile, filepath::FilePath}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendingFile, PendingFileType}, workspace_absolute_path, write_file_entry};

pub async fn undo(workspace_dir: PathBuf) -> Result<(), PVCSError>{
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let mut tx = workspace_db.transaction().await?;
    let mut db = open_db(&workspace_dir).await?;
    let blobs_dir = blobs_dir(&workspace_dir);

    for pending_file in get_workspace(&mut tx).await?.pending_files().exec(&mut tx).await? {
        if !pending_file.selected { continue; }

        let workspace_dir = workspace_dir.clone();
        let pending_file_path = pending_file.file_path.clone();

        match (&pending_file.pending_file_type, &pending_file.is_dir) {
            (PendingFileType::Add, true) => tokio::fs::remove_dir_all(workspace_absolute_path(&workspace_dir, &pending_file_path)).await?,
            (PendingFileType::Add, false) => tokio::fs::remove_file(workspace_absolute_path(&workspace_dir, &pending_file_path)).await?,
            (PendingFileType::Changed { changed_file_id: prev_file_id }, true) => {
                for prev_desc in PendingFile::get_descendants(&mut tx, &pending_file_path).await? {
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.file_path)).await?,
                        false => {
                            let committed_file = CommittedFile::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                            write_file_entry(workspace_absolute_path(&workspace_dir, &prev_desc.file_path), blobs_dir.clone(), committed_file.entry.0).await?
                        },
                    }
                }
            },
            (PendingFileType::Changed { changed_file_id: prev_file_id }, false) => {
                let committed_file = CommittedFile::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                write_file_entry(workspace_absolute_path(&workspace_dir, &pending_file_path), blobs_dir.clone(), committed_file.entry.0).await?;
            },
            (PendingFileType::Delete { delete_file_id: prev_file_id }, true) => {
                let prev_decendants = PendingFile::get_descendants(&mut tx, &pending_file_path).await?;
                for prev_desc in prev_decendants {
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_absolute_path(&workspace_dir, &prev_desc.file_path)).await?,
                        false => {
                            let committed_file = CommittedFile::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find CommittedFile with {:?}", prev_file_id));
                            write_file_entry(workspace_absolute_path(&workspace_dir, &prev_desc.file_path), blobs_dir.clone(), committed_file.entry.0).await?
                        },
                    }
                }
            },
            (PendingFileType::Delete { delete_file_id: prev_file_id }, false) => {
                let committed_file = CommittedFile::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find CommittedFile with {:?}", prev_file_id));
                write_file_entry(workspace_absolute_path(&workspace_dir, &pending_file_path), blobs_dir.clone(), committed_file.entry.0).await?;
            },
            (PendingFileType::Renamed { renamed_file_id: prev_file_id }, true) => {
                let path = FilePath::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find Path with {:?}", prev_file_id));
                let prev_path = workspace_absolute_path(&workspace_dir, &path.file_path);
                tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                tokio::fs::rename(current_path, prev_path).await?;
            },
            (PendingFileType::Renamed { renamed_file_id: prev_file_id }, false) => {
                let path = FilePath::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find Path with {:?}", prev_file_id));
                let prev_path = workspace_absolute_path(&workspace_dir, &path.file_path);
                tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                tokio::fs::rename(current_path, prev_path).await?;
            },
            (PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: prev_file_id }, true) => {
                let path = FilePath::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find Path with {:?}", prev_file_id));
                {
                    let prev_path = workspace_absolute_path(&workspace_dir, &path.file_path);
                    tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                    let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                    tokio::fs::rename(current_path, prev_path).await?;
                }

                for prev_desc in PendingFile::get_descendants(&mut tx, &pending_file_path).await? {
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.file_path)).await?,
                        false => {
                            let committed_file = CommittedFile::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                            write_file_entry(workspace_absolute_path(&workspace_dir, &prev_desc.file_path), blobs_dir.clone(), committed_file.entry.0).await?
                        },
                    }
                }
            },
            (PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: prev_file_id }, false) => {
                let path = FilePath::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find Path with {:?}", prev_file_id));
                {
                    let prev_path = workspace_absolute_path(&workspace_dir, &path.file_path);
                    tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                    let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                    tokio::fs::rename(current_path, prev_path).await?;
                }

                let committed_file = CommittedFile::filter_by_file_id(prev_file_id).first().exec(&mut db).await?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                write_file_entry(workspace_absolute_path(&workspace_dir, &path.file_path), blobs_dir.clone(), committed_file.entry.0).await?;
            },
        }

        pending_file.delete().exec(&mut tx).await?;
    }

    tx.commit().await?;
    Ok(())
}
