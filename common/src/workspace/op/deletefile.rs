use std::path::PathBuf;

use crate::{db::{commit::Commit, committedfile::CommittedFile, datetime::DateTime, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, db_path, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile, PendingFileId}, workspace_db_path, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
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
                    let committed_file = CommittedFile::get(&db_r, &ancestry.child_file_id)?.unwrap();

                    workspace_rw.insert(PendingFile {
                        pending_file_id: PendingFileId::new(&DateTime(chrono::Utc::now())),
                        path: path.clone(),
                        pending_file_type: PendindFileType::Delete(ancestry.child_file_id),
                        is_dir: committed_file.entry.is_dir(),
                        selected: true,
                    })?; 
                }
            },
        }
    }

    if file_path.is_dir() {
        tokio::fs::remove_dir_all(file_path).await?;
    } else {
        tokio::fs::remove_file(file_path).await?;
    }

    workspace_rw.commit()?;    
    Ok(())
}