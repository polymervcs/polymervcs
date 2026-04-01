use std::path::PathBuf;

use crate::{db::{commit::Commit, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace_from_rw, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_absolute_path};

pub async fn rename_file(workspace_dir: &PathBuf, from_path: &String, to_path: String) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let working_parent = get_workspace_from_rw(&workspace_db_rw)?.working_parent;
    let db = open_db(&workspace_dir)?;
    let db_r = db.r_transaction()?;
    
    if let Some(pending_file) = PendingFile::get_rw(&workspace_db_rw, from_path.clone())? {
        match &pending_file.pending_file_type {
            PendindFileType::Add => {
                let mut new_pending_file = pending_file.clone();
                new_pending_file.path = to_path;
                workspace_db_rw.update(pending_file, new_pending_file)?;
            },
            PendindFileType::Changed(file_id) => {
                let mut new_pending_file = pending_file.clone();
                new_pending_file.path = to_path;
                new_pending_file.pending_file_type = PendindFileType::RenamedAndChanged(*file_id);
                workspace_db_rw.update(pending_file, new_pending_file)?;
            },
            PendindFileType::Renamed(file_id) => {
                let mut new_pending_file = pending_file.clone();
                new_pending_file.path = to_path;
                new_pending_file.pending_file_type = PendindFileType::RenamedAndChanged(*file_id);
                workspace_db_rw.update(pending_file, new_pending_file)?;
            },
            PendindFileType::RenamedAndChanged(file_id) => {
                let mut new_pending_file = pending_file.clone();
                new_pending_file.path = to_path;
                workspace_db_rw.update(pending_file, new_pending_file)?;
            },
            PendindFileType::Delete(_) => {},
        }
    } else {
        match working_parent {
            Parent::Branch(branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                if let Some(commit) = Commit::get(&db_r, &commit_id)? {
                    let Some(prev_root_from_commit) = Ancestry::get(&db_r, &None, &commit.root_file_id)? else {
                        return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                    }; 
                    let ancestry = Ancestry::get_at_path(&db_r, &prev_root_from_commit, &from_path)?.unwrap();
                    if PendingFile::get_rw(&workspace_db_rw, from_path.clone())?.is_none() {
                        workspace_db_rw.insert(PendingFile {
                            path: to_path.clone(),
                            pending_file_type: PendindFileType::Renamed(ancestry.child_file_id),
                            is_dir: workspace_absolute_path(&workspace_dir, &to_path).is_dir(),
                            selected: true,
                        })?; 
                    }
                }
            },
        }
    }

    // if let Some(working_parent) = working_parent {
    //     match working_parent {
    //         Parent::Branch(branch_id) => todo!(),
    //         Parent::Commit(commit_id) => {
    //             if let Some(commit) = Commit::get(&db_r, &commit_id)? {                    
    //                 let ancestry = Ancestry::get_at_path(&db_r, &commit.root_file_id, &path)?.unwrap();
    //                 if PendingFile::get_rw(&workspace_rw, path.clone())?.is_none() {
    //                     workspace_rw.insert(PendingFile {
    //                         path,
    //                         pending_file_type: PendindFileType::Changed(ancestry.file_id),
    //                         is_dir: file_path.is_dir(),
    //                         selected: true,
    //                     })?; 
    //                 }
    //             }
    //         },
    //     }
    // }
    
    workspace_db_rw.commit()?;    
    Ok(())    
}