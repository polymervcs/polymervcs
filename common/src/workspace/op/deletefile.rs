use std::path::PathBuf;

use crate::{db::datetime::DateTime, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile, PendingFileId, PendingFileKey}, workspace_db_path, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();

    let workspace_rw = workspace_db.rw_transaction()?;
    if let Some(pending_file) = workspace_rw.get().secondary::<PendingFile>(PendingFileKey::path, path.clone())? {
        workspace_rw.remove(pending_file)?;
    } else {
        workspace_rw.insert(PendingFile {
            pending_file_id: PendingFileId::new(&DateTime(chrono::Utc::now())),
            path,
            pending_file_type: PendindFileType::Delete,
            selected: false,
        })?;
    }
    workspace_rw.commit()?;    

    Ok(())
}
