use std::path::PathBuf;

use native_db::transaction::RwTransaction;

use crate::{open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::PendingFile, workspace_db_path, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let workspace_rw = workspace_db.rw_transaction()?;
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();
    delete_file_inner(&workspace_rw, &workspace_dir, &path)?;
    workspace_rw.commit()?;    
    Ok(())
}

fn delete_file_inner<'a>(workspace_rw: &RwTransaction<'a>, workspace_dir: &PathBuf, path: &String) -> Result<(), PVCSError> {
    if let Some(pending_file) = PendingFile::get_rw(workspace_rw, path.clone())? {
        if pending_file.is_dir {
            let children = PendingFile::get_children_rw(workspace_rw, pending_file.path.clone())?;
            for child in children {
                delete_file_inner(workspace_rw, workspace_dir, &child.path)?;
            }
        }
        
        workspace_rw.remove(pending_file)?;
    }

    Ok(())
}
