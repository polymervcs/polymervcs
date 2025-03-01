use std::path::PathBuf;

use native_db::transaction::{RTransaction, RwTransaction};

use crate::{db::{commit::Commit, committedfile::CommittedFile, datetime::DateTime, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, db_path, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile, PendingFileId}, workspace_db_path, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_db_path(&workspace_dir))?;
    let working_parent = get_workspace(&workspace_db)?.working_parent;
    let workspace_rw = workspace_db.rw_transaction()?;
    let db = open_db(&db_path(&workspace_dir))?;
    let db_r = db.r_transaction()?;
    
    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();
    
    delete_pending_file_inner(&workspace_rw, &workspace_dir, &path)?;
    
    if let Some(working_parent) = working_parent {
        match working_parent {
            Parent::Branch(branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                if let Some(commit) = Commit::get(&db_r, &commit_id)? {
                    delete_committed_file_inner(&db_r, &workspace_rw, &path, &commit.root_file_id)?;
                }
            },
        }
    }

    workspace_rw.commit()?;    
    Ok(())
}

fn delete_pending_file_inner<'a>(workspace_rw: &RwTransaction<'a>, workspace_dir: &PathBuf, path: &String) -> Result<(), PVCSError> {
    let Some(pending_file) = PendingFile::get_rw(workspace_rw, path.clone())? else {
        return Ok(())
    };

    if pending_file.is_dir {
        let children = PendingFile::get_children_rw(workspace_rw, pending_file.path.clone())?;
        for child in children {
            delete_pending_file_inner(workspace_rw, workspace_dir, &child.path)?;
        }
    }
    workspace_rw.remove(pending_file)?;
    
    Ok(())
}

fn delete_committed_file_inner<'a>(db_r: &RTransaction<'a>, workspace_rw: &RwTransaction<'a>, path: &String, committed_parent_file_id: &FileId) -> Result<(), PVCSError> {
    let Some(ancestry) = Ancestry::get_r(db_r, &committed_parent_file_id, path.clone())? else {
        return Ok(());
    };

    let Some(committed_file) = CommittedFile::get(db_r, &ancestry.child_file_id)? else {
        return Ok(());
    };
    
    workspace_rw.insert(PendingFile {
        pending_file_id: PendingFileId::new(&DateTime(chrono::Utc::now())),
        path: path.clone(),
        pending_file_type: PendindFileType::Delete,
        is_dir: committed_file.entry.is_dir(),
        selected: true,
    })?;    

    Ok(())
}