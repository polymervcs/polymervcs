use std::path::PathBuf;

use crate::{db::{commit::Commit, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, db_path, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_db_path, workspace_relative_path};

pub async fn change_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let working_parent = get_workspace(&workspace_db)?.working_parent;
    let workspace_rw = workspace_db.rw_transaction()?;
    let db = open_db(&db_path(&workspace_dir))?;
    let db_r = db.r_transaction()?;
    
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();
    
    if let Some(working_parent) = working_parent {
        match working_parent {
            Parent::Branch(branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                if let Some(commit) = Commit::get(&db_r, &commit_id)? {                    
                    let ancestry = Ancestry::get_at_path(&db_r, &commit.root_file_id, &path)?.unwrap();
                    if PendingFile::get_rw(&workspace_rw, path.clone())?.is_none() {
                        workspace_rw.insert(PendingFile {
                            path,
                            pending_file_type: PendindFileType::Changed(ancestry.file_id),
                            is_dir: file_path.is_dir(),
                            selected: true,
                        })?; 
                    }
                }
            },
        }
    }
    
    // Path should have already been deleted on disk
    workspace_rw.commit()?;    
    Ok(())
}