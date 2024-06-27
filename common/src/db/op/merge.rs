use std::{env, fs, path::PathBuf};

use native_db::Database;

use crate::{db::{committedfile::CommittedFile, file::FileEntry, manytomany::ancestries::{Ancestries, AncestriesKey}, to_bytes, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::{get_branch, get_latest_commit, refreshpending::refresh_pending};

pub fn merge(db: &Database, blob_path: &PathBuf, branch_name: &String) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    
    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(VCError::FindError("Active workspace does not exist".to_owned()));
    };

    if workspace.merge.is_some() {
        return Err(VCError::FindError("Active workspace already has a merge in progress".to_owned()));
    }

    let Some(from_branch) = get_branch(&r, branch_name)? else {
        return Err(VCError::FindError(format!("Branch named {} does not exist", branch_name)));
    };

    let Some(latest_commit) = get_latest_commit(&r, &from_branch)? else {
        return Err(VCError::FindError(format!("Cannot get latest commit on branch {}", branch_name)));
    };
    
    // write files from merge
    for ancestry in r.scan().secondary::<Ancestries>(AncestriesKey::root_full_id)?.start_with(latest_commit.root_win_file_id) {
        let ancestry = ancestry.unwrap();
        let committed_file = r.get().primary::<CommittedFile>(ancestry.file_id)?.unwrap();
        let full_path = env::current_dir()?.join(ancestry.path);
        match committed_file.entry {
            FileEntry::File(bytes) => {
                let bytes = to_bytes(&bytes, blob_path)?;
                if let Some(parent) = full_path.parent() {
                    fs::create_dir_all(parent)?;
                }                
                fs::write(full_path, bytes)?;
            },
            FileEntry::Directory => {
                fs::create_dir_all(full_path)?; 
            },
        }
    }
    
    //TODO: implement merge resolving
    refresh_pending(&db)?;

    let mut new_workspace = workspace.clone();
    new_workspace.merge = Some((from_branch.branch_id, latest_commit.commit_id));
    let rw = db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    rw.commit()?;

    Ok(())
}