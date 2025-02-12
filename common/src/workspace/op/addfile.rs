use std::path::PathBuf;

use crate::{db::datetime::DateTime, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile, PendingFileId}, workspace_db_path, workspace_relative_path};

pub async fn add_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let pending_file_id = PendingFileId::new(&DateTime(chrono::Utc::now()));
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().into();

    let workspace_rw = workspace_db.rw_transaction()?;
    workspace_rw.insert(PendingFile { pending_file_id, path, pending_file_type: PendindFileType::Add, })?;    
    workspace_rw.commit()?;

    Ok(())
}
