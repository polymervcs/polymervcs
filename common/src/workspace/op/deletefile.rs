use std::path::PathBuf;

use crate::{db::{commit::Commit, committedfile::CommittedFile, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(workspace_dir).await?;
    let working_parent = get_workspace(&workspace_db)?.working_parent;
    let workspace_rw = workspace_db.rw_transaction()?;
    let db = open_db(&workspace_dir).await?;
    let db_r = db.r_transaction()?;
    
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();

    if let Some(working_parent) = working_parent {
        tracing::debug!("delete_file() working_parent: {:?}", working_parent);
        match working_parent {
            Parent::Branch(branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                if let Some(commit) = Commit::get(&db_r, &commit_id)? {
                    
                    let ancestry = Ancestry::get_at_path(&db_r, &commit.root_file_id, &path)?.unwrap();
                    let committed_file = CommittedFile::get(&db_r, &ancestry.file_id)?.unwrap();
                    
                    tracing::debug!("delete_file() PendingFile delete");
                    workspace_rw.insert(PendingFile {
                        path: path.clone(),
                        pending_file_type: PendindFileType::Delete(ancestry.file_id),
                        is_dir: committed_file.entry.is_dir(),
                        selected: true,
                    })?; 
                }
            },
        }
    }

    // if let Some(old) = PendingFile::get_rw(&workspace_rw, path)? {
    //     tracing::debug!("Removing old PendingFile?");
    //     workspace_rw.remove(old)?;
    // };
    
    // Path should have already been deleted on disk
    workspace_rw.commit()?;    
    Ok(())
}