use std::path::PathBuf;

use crate::{db::{commit::Commit, committedfile::CommittedFile, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace_from_rw, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let working_parent = get_workspace_from_rw(&workspace_db_rw)?.working_parent;
    let db = open_db(&workspace_dir)?;
    let db_r = db.r_transaction()?;
    
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();

    tracing::debug!("delete_file() working_parent: {:?}", working_parent);
    match working_parent {
        Parent::Branch(branch_id) => todo!(),
        Parent::Commit(commit_id) => {
            if let Some(commit) = Commit::get(&db_r, &commit_id)? {
                let Some(prev_root_from_commit) = Ancestry::get(&db_r, &None, &commit.root_file_id)? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                }; 

                let ancestry = Ancestry::get_at_path(&db_r, &prev_root_from_commit, &path)?.unwrap();
                let committed_file = CommittedFile::get(&db_r, &ancestry.child_file_id)?.unwrap();
                
                tracing::debug!("delete_file() PendingFile delete");
                workspace_db_rw.insert(PendingFile {
                    path: path.clone(),
                    pending_file_type: PendindFileType::Delete(ancestry.child_file_id),
                    is_dir: committed_file.entry.is_dir(),
                    selected: true,
                })?; 
            }
        },
    }

    // if let Some(old) = PendingFile::get_rw(&workspace_rw, path)? {
    //     tracing::debug!("Removing old PendingFile?");
    //     workspace_rw.remove(old)?;
    // };
    
    // Path should have already been deleted on disk
    workspace_db_rw.commit()?;    
    Ok(())
}