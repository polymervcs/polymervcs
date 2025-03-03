use std::path::PathBuf;

use crate::{blobs_dir, db::committedfile::CommittedFile, db_path, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_db_path, write_file_entry};

pub async fn undo<'a>(workspace_dir: PathBuf, path: String) -> Result<(), PVCSError>{
    let blobs_dir = blobs_dir(&workspace_dir);
    
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let workspace_rw = workspace_db.rw_transaction()?;
    
    let db = open_db(&db_path(&workspace_dir))?;
    let db_r = db.r_transaction()?;
    
    let Some(pending_file) = PendingFile::get_rw(&workspace_rw, path.clone())? else {
        return Ok(())
    };
    
    {
        let pending_file = pending_file.clone();
        match pending_file.pending_file_type {
            PendindFileType::Add => match &pending_file.is_dir {
                true => tokio::fs::remove_dir_all(&pending_file.path).await?,
                false => tokio::fs::remove_file(&pending_file.path).await?
            },
            PendindFileType::Changed(prev_file_id) => match pending_file.is_dir {
                true => {
                    let prev_decendants = PendingFile::get_descendants_rw(&workspace_rw, pending_file.path.clone())?;
                    for prev_desc in prev_decendants {
                        let workspace_dir = workspace_dir.clone();
                        match prev_desc.is_dir {
                            true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.path)).await?,
                            false => {
                                let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                                write_file_entry(workspace_dir, prev_desc.path.into(), blobs_dir.clone(), committed_file).await?
                            },
                        }
                    }    
                },
                false => {
                    let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                    write_file_entry(workspace_dir, pending_file.path.into(), blobs_dir.clone(), committed_file).await?;
                },
            },
            PendindFileType::Delete(prev_file_id) => match pending_file.is_dir {
                true => {
                    let prev_decendants = PendingFile::get_descendants_rw(&workspace_rw, pending_file.path.clone())?;
                    for prev_desc in prev_decendants {
                        let workspace_dir = workspace_dir.clone();
                        match prev_desc.is_dir {
                            true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.path)).await?,
                            false => {
                                let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                                write_file_entry(workspace_dir, prev_desc.path.into(), blobs_dir.clone(), committed_file).await?
                            },
                        }
                    }    
                },
                false => {
                    let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                    write_file_entry(workspace_dir, pending_file.path.into(), blobs_dir.clone(), committed_file).await?;
                },
            }
        }
    }

    workspace_rw.remove(pending_file)?;
    Ok(workspace_rw.commit()?)
}