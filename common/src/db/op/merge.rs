use std::{env, fs};

use native_db::DatabaseBuilder;

use crate::{db::{committedfile::CommittedFile, file::FileEntry, manytomany::ancestries::{Ancestries, AncestriesKey}, to_bytes, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::{get_branch, get_latest_commit, open::open, refreshpending::refresh_pending_with_db};

pub fn merge(branch_name: &String) -> Result<(), VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;
    let r = db.r_transaction()?;
    
    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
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
    for ancestry in r.scan().secondary::<Ancestries>(AncestriesKey::get_secondary_key_root_full_id)?.start_with(latest_commit.root_win_file_id.0) {
        let committed_file = r.get().primary::<CommittedFile>(ancestry.file_id.0)?.unwrap();
        let full_path = env::current_dir()?.join(ancestry.path);
        match committed_file.entry {
            FileEntry::File(bytes) => {
                let bytes = to_bytes(&r, &bytes)?;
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
    refresh_pending_with_db(&db)?;

    let mut new_workspace = workspace.clone();
    new_workspace.merge = Some((from_branch.branch_id, latest_commit.commit_id));
    let rw = db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    rw.commit()?;

    Ok(())
}