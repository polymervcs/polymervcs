use native_db::transaction::RwTransaction;
use relative_path::RelativePathBuf;

use crate::{db::datetime::DateTime, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile, PendingFileId}, workspace_workspace_db_path, workspace_relative_path, PVCS_ROOT_DIR};

pub async fn add_file(workspace_dir: &RelativePathBuf, file_path: &RelativePathBuf, relative_path: RelativePathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_workspace_db_path(&workspace_dir))?;
    let workspace_rw = workspace_db.rw_transaction()?;
    add_file_inner(&workspace_rw, workspace_dir, file_path, &relative_path)?;
    workspace_rw.commit()?;

    Ok(())
}

fn add_file_inner<'a>(workspace_rw: &RwTransaction<'a>, workspace_dir: &RelativePathBuf, file_path: &RelativePathBuf, relative_path: &RelativePathBuf) -> Result<(), PVCSError> {
    let is_dir = file_path.to_path("").is_dir();
    if let Some(old) = PendingFile::get_rw(workspace_rw, relative_path.to_string())? {
        workspace_rw.remove(old)?;
    }
    workspace_rw.insert(PendingFile {
        pending_file_id: PendingFileId::new(&DateTime(chrono::Utc::now())),
        path: relative_path.to_string().clone(),
        pending_file_type: PendindFileType::Add,
        is_dir,
        selected: true,
    })?;

    if is_dir {
        for entry in std::fs::read_dir(file_path.to_path(""))? {
            let entry = RelativePathBuf::from_path((entry?).path())?;
            let relative_path = workspace_relative_path(&workspace_dir, &entry);
            add_file_inner(workspace_rw, workspace_dir, &entry, &relative_path)?
        }
    }
    
    Ok(())
}
