use relative_path::RelativePathBuf;

use crate::{db::committedfile::CommittedFile, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_blobs_dir, workspace_db_path, workspace_workspace_db_path, write_file_entry, BLOBS_DIR};

pub async fn undo<'a>(workspace_dir: RelativePathBuf) -> Result<(), PVCSError>{
    let blobs_dir = workspace_blobs_dir(&workspace_dir);
    
    let workspace_db = open_workspace_db(&workspace_workspace_db_path(&workspace_dir))?;
    let workspace_rw = workspace_db.rw_transaction()?;
    
    let db = open_db(&workspace_db_path(&workspace_dir))?;
    let db_r = db.r_transaction()?;
    
    for pending_file in PendingFile::get_all_rw(&workspace_rw)? {
        if !pending_file.selected { continue; }
        
        let workspace_dir = workspace_dir.clone();
        let pending_file_path = pending_file.path.clone();

        match (&pending_file.pending_file_type, &pending_file.is_dir) {
            (PendindFileType::Add, true) => tokio::fs::remove_dir_all(pending_file_path).await?,
            (PendindFileType::Add, false) => tokio::fs::remove_file(pending_file_path).await?,
            (PendindFileType::Changed(prev_file_id), true) => {
                let prev_decendants = PendingFile::get_descendants_rw(&workspace_rw, pending_file_path)?;
                for prev_desc in prev_decendants {
                    let workspace_dir = workspace_dir.clone();
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.path).to_path("")).await?,
                        false => {
                            let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                            write_file_entry(workspace_dir, prev_desc.path.into(), blobs_dir.clone(), committed_file).await?
                        },
                    }
                }    
            },
            (PendindFileType::Changed(prev_file_id), false) => {
                let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                write_file_entry(workspace_dir, pending_file_path.into(), blobs_dir.clone(), committed_file).await?;
            },
            (PendindFileType::Delete(prev_file_id), true) => {
                let prev_decendants = PendingFile::get_descendants_rw(&workspace_rw, pending_file_path)?;
                for prev_desc in prev_decendants {
                    let workspace_dir = workspace_dir.clone();
                    match prev_desc.is_dir {
                        true => tokio::fs::create_dir_all(workspace_dir.join(&prev_desc.path).to_path("")).await?,
                        false => {
                            let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                            write_file_entry(workspace_dir, prev_desc.path.into(), blobs_dir.clone(), committed_file).await?
                        },
                    }
                } 
            },
            (PendindFileType::Delete(prev_file_id), false) => {
                let committed_file = CommittedFile::get(&db_r, &prev_file_id)?.expect(&format!("Could not find CommittedFile with FileId {:?}", prev_file_id));
                write_file_entry(workspace_dir, pending_file_path.into(), blobs_dir.clone(), committed_file).await?;
            },
        }
        
        workspace_rw.remove(pending_file)?;
    }

    Ok( workspace_rw.commit()?)
}
