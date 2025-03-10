
use std::path::PathBuf;

use crate::{blobs_dir, db::{committedfile::CommittedFile, manytomany::ancestry::Ancestry}, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_absolute_path, write_file_entry};

pub async fn undo<'a>(workspace_dir: PathBuf) -> Result<(), PVCSError>{
    let workspace_db = open_workspace_db(&workspace_dir).await?;
    let workspace_rw = workspace_db.rw_transaction()?;
    let db = open_db(&workspace_dir).await?;
    let db_r = db.r_transaction()?;
    let blobs_dir = blobs_dir(&workspace_dir);

    for pending_file in PendingFile::get_all_rw(&workspace_rw)? {
        if !pending_file.selected { continue; }
        
        let workspace_dir = workspace_dir.clone();
        let pending_file_path = pending_file.path.clone();

        match (&pending_file.pending_file_type, &pending_file.is_dir) {
            (PendindFileType::Add, true) => tokio::fs::remove_dir_all(workspace_absolute_path(&workspace_dir, &pending_file_path)).await?,
            (PendindFileType::Add, false) => tokio::fs::remove_file(workspace_absolute_path(&workspace_dir, &pending_file_path)).await?,
            (PendindFileType::Changed(prev_file_id), true) => {
                for prev_desc in  PendingFile::get_descendants_rw(&workspace_rw, pending_file_path)? {
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.path)).await?,
                        false => {
                            let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                            write_file_entry(workspace_absolute_path(&workspace_dir, &prev_desc.path), blobs_dir.clone(), committed_file).await?
                        },
                    }
                }
            },
            (PendindFileType::Changed(prev_file_id), false) => {
                let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                write_file_entry(workspace_absolute_path(&workspace_dir, &pending_file_path), blobs_dir.clone(), committed_file).await?;
            },
            (PendindFileType::Delete(prev_file_id), true) => {
                let prev_decendants = PendingFile::get_descendants_rw(&workspace_rw, pending_file_path)?;
                for prev_desc in prev_decendants {
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_absolute_path(&workspace_dir, &prev_desc.path)).await?,
                        false => {
                            let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                            write_file_entry(workspace_absolute_path(&workspace_dir, &prev_desc.path), blobs_dir.clone(), committed_file).await?
                        },
                    }
                } 
            },
            (PendindFileType::Delete(prev_file_id), false) => {
                let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                write_file_entry(workspace_absolute_path(&workspace_dir, &pending_file_path), blobs_dir.clone(), committed_file).await?;
            },
            (PendindFileType::Renamed(prev_file_id), true) => {
                let ancestry = Ancestry::get_from_file_id(&db_r, prev_file_id)?.expect(&format!("Could not find Ancestry with FileId {:?}", prev_file_id));
                let prev_path = workspace_absolute_path(&workspace_dir, &ancestry.path);
                tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                tokio::fs::rename(current_path, prev_path).await?;
            },
            (PendindFileType::Renamed(prev_file_id), false) => {
                let ancestry = Ancestry::get_from_file_id(&db_r, prev_file_id)?.expect(&format!("Could not find Ancestry with FileId {:?}", prev_file_id));
                let prev_path = workspace_absolute_path(&workspace_dir, &ancestry.path);
                tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                tokio::fs::rename(current_path, prev_path).await?;
            },
            (PendindFileType::RenamedAndChanged(prev_file_id), true) => {
                let ancestry = Ancestry::get_from_file_id(&db_r, prev_file_id)?.expect(&format!("Could not find Ancestry with FileId {:?}", prev_file_id));
                {
                    let prev_path = workspace_absolute_path(&workspace_dir, &ancestry.path);
                    tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                    let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                    tokio::fs::rename(current_path, prev_path).await?;
                }

                for prev_desc in PendingFile::get_descendants_rw(&workspace_rw, pending_file_path)? {
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.path)).await?,
                        false => {
                            let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                            write_file_entry(workspace_absolute_path(&workspace_dir, &prev_desc.path), blobs_dir.clone(), committed_file).await?
                        },
                    }
                }
            },
            (PendindFileType::RenamedAndChanged(prev_file_id), false) => {
                let ancestry = Ancestry::get_from_file_id(&db_r, prev_file_id)?.expect(&format!("Could not find Ancestry with FileId {:?}", prev_file_id));
                {
                    let prev_path = workspace_absolute_path(&workspace_dir, &ancestry.path);
                    tokio::fs::create_dir_all(prev_path.parent().unwrap()).await?;
                    let current_path = workspace_absolute_path(&workspace_dir, &pending_file_path);
                    tokio::fs::rename(current_path, prev_path).await?;
                }

                let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                write_file_entry(workspace_absolute_path(&workspace_dir, &ancestry.path), blobs_dir.clone(), committed_file).await?;
            },
        }
        
        workspace_rw.remove(pending_file)?;
    }

    Ok( workspace_rw.commit()?)
}
