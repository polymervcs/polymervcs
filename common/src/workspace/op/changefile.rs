use std::path::PathBuf;

use native_db::transaction::{RTransaction, RwTransaction};

use crate::{db::{commit::Commit, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace_from_rw, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_relative_path};

pub async fn change_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let working_parent = get_workspace_from_rw(&workspace_db_rw)?.working_parent;
    let db = open_db(workspace_dir)?;
    let db_r = db.r_transaction()?;
    
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();
    
    match working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(&db_r)? {
                let Some(prev_root_from_branch) = Ancestry::get(&db_r, &None, &parent_commit.root_file_id)? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &parent_commit.root_file_id)));
                };
                create_pending_file(&db_r, &workspace_db_rw, file_path, &prev_root_from_branch, path)?;
            }
        },
        Parent::Commit(commit_id) => {
            if let Some(commit) = Commit::get(&db_r, &commit_id)? {          
                let Some(prev_root_from_commit) = Ancestry::get(&db_r, &None, &commit.root_file_id)? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                };          
                create_pending_file(&db_r, &workspace_db_rw, file_path, &prev_root_from_commit, path)?;
            }
        },
    }
    
    // Path should have already been deleted on disk
    workspace_db_rw.commit()?;    
    Ok(())
}

fn create_pending_file(db_r: &RTransaction, workspace_rw: &RwTransaction, file_path: &PathBuf, root: &Ancestry, path: String) -> Result<(), PVCSError> {
    if let Some(ancestry) = Ancestry::get_at_path(&db_r, root, &path)? {
        if PendingFile::get_rw(&workspace_rw, path.clone())?.is_none() {
            workspace_rw.insert(PendingFile {
                path,
                pending_file_type: PendindFileType::Changed(ancestry.child_file_id),
                is_dir: file_path.is_dir(),
                selected: true,
            })?; 
        }
    }

    Ok(())
}