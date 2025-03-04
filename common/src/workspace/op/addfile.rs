use std::path::PathBuf;

use native_db::transaction::RwTransaction;

use crate::{db::datetime::DateTime, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile, PendingFileId}, workspace_db_path, workspace_relative_path, PVCS_ROOT_DIR};

pub async fn add_file(workspace_dir: &PathBuf, file_path: &PathBuf, relative_path: String) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let workspace_rw = workspace_db.rw_transaction()?;
    add_file_inner(&workspace_rw, workspace_dir, file_path, &relative_path)?;
    workspace_rw.commit()?;

    Ok(())
}

fn add_file_inner<'a>(workspace_rw: &RwTransaction<'a>, workspace_dir: &PathBuf, file_path: &PathBuf, relative_path: &String) -> Result<(), PVCSError> {
    if let Some(old) = PendingFile::get_rw(workspace_rw, relative_path.clone())? {
        workspace_rw.remove(old)?;
    }
    workspace_rw.insert(PendingFile {
        pending_file_id: PendingFileId::new(&DateTime(chrono::Utc::now())),
        path: relative_path.clone(),
        pending_file_type: PendindFileType::Add,
        is_dir: file_path.is_dir(),
        selected: true,
    })?;

    if file_path.is_dir() {
        for entry in std::fs::read_dir(file_path)? {
            let entry = entry?;
            let relative_path = workspace_relative_path(&workspace_dir, &entry.path()).to_str().unwrap().to_string();
            add_file_inner(workspace_rw, workspace_dir, &entry.path(), &relative_path)?
        }
    }
    
    Ok(())
}
