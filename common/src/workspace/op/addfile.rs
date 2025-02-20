use std::path::PathBuf;

use crate::{db::datetime::DateTime, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile, PendingFileId, PendingFileKey}, workspace_db_path, workspace_relative_path};

pub async fn add_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();
    if path.starts_with(".pvcs/") {
        return Ok(());
    }
    
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let pending_file_id = PendingFileId::new(&DateTime(chrono::Utc::now()));

    let workspace_rw = workspace_db.rw_transaction()?;
    if let Some(old) = workspace_rw.get().secondary::<PendingFile>(PendingFileKey::path, path.clone())? {
        workspace_rw.remove(old)?;
    }
    workspace_rw.insert(PendingFile { pending_file_id, path, pending_file_type: PendindFileType::Add, selected: true })?;
    workspace_rw.commit()?;

    Ok(())
}
