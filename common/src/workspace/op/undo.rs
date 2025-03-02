use std::{path::PathBuf, sync::Arc};

use native_db::transaction::{RTransaction, RwTransaction};

use crate::{blobs_dir, db::{committedfile::CommittedFile, file::{FileEntry, FileId}}, db_path, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_db_path, write_file_entry_file};

pub async fn undo<'a>(workspace_dir: &PathBuf, path: String) -> Result<(), PVCSError>{
    let blobs_dir = blobs_dir(&workspace_dir);
    
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let workspace_r = workspace_db.r_transaction()?;
    
    let db = open_db(&db_path(&workspace_dir))?;
    let db_r = db.r_transaction()?;
    
    let Some(pending_file) = PendingFile::get_r(&workspace_r, path.clone())? else {
        return Ok(())
    };
    
    let res = Box::pin(undo_inner(workspace_dir, &db_r, &workspace_r, &blobs_dir, pending_file)).await?;
    
    let workspace_rw = workspace_db.rw_transaction()?;
    workspace_rw.commit()?;

    Ok(())
}

async fn undo_inner<'a>(workspace_dir: &PathBuf, db_r: &RTransaction<'a>, workspace_r: &RTransaction<'a>, blobs_dir: &PathBuf, pending_file: PendingFile) -> Result<(), PVCSError> {
    Ok(match pending_file.pending_file_type {
        PendindFileType::Add => todo!(),
        PendindFileType::Changed(file_id) => {
            undo_inner_change(workspace_dir, db_r, workspace_r, blobs_dir, pending_file, file_id).await?
        },
        PendindFileType::Delete(file_id) => {
            undo_inner_delete(workspace_dir, db_r, workspace_r, blobs_dir, pending_file, file_id).await?
        },
    })
}

async fn undo_inner_change<'a>(workspace_dir: &PathBuf, db_r: &RTransaction<'a>, workspace_r: &RTransaction<'a>, blobs_dir: &PathBuf, pending_file: PendingFile, prev_file_id: FileId) -> Result<PendingFile, PVCSError> {
    let Some(committed_file) = CommittedFile::get(&db_r, &prev_file_id)? else {
        return Err(PVCSError::FindError(format!("Could not find committed file with id {:?}", &prev_file_id)));
    };

    match committed_file.entry {
        FileEntry::File(blob_ids) => {
            write_file_entry_file(workspace_dir.join(&pending_file.path), blobs_dir.clone(), &blob_ids).await?;
        },
        FileEntry::Directory => {
            for pending_child in PendingFile::get_descendants_r(workspace_r, pending_file.path.clone())? {
                Box::pin(undo_inner(workspace_dir, db_r, &workspace_r, &blobs_dir, pending_child)).await?;
            }
        },
    }

    Ok(pending_file)
}

async fn undo_inner_delete<'a>(workspace_dir: &PathBuf, db_r: &RTransaction<'a>, workspace_r: &RTransaction<'a>, blobs_dir: &PathBuf, pending_file: PendingFile, prev_file_id: FileId) -> Result<PendingFile, PVCSError> {
    let Some(committed_file) = CommittedFile::get(&db_r, &prev_file_id)? else {
        return Err(PVCSError::FindError(format!("Could not find committed file with id {:?}", &prev_file_id)));
    };

    match committed_file.entry {
        FileEntry::File(blob_ids) => {
            write_file_entry_file(workspace_dir.join(&pending_file.path), blobs_dir.clone(), &blob_ids).await?;
        },
        FileEntry::Directory => {
            tokio::fs::create_dir_all(&pending_file.path).await?;
            for pending_child in PendingFile::get_descendants_r(workspace_r, pending_file.path.clone())? {
                Box::pin(undo_inner(workspace_dir, db_r, workspace_r, &blobs_dir, pending_child)).await?;
            }
        },
    }

    Ok(pending_file)
}