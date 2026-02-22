use std::{collections::HashMap, path::PathBuf, sync::Arc};

use tokio::task::JoinSet;

use crate::{blobs_dir, db::{commit::{Commit, CommitId}, committedfile::CommittedFile, diff::find_diffs, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, path::Path}, delete_file_entry, get_workspace_from_rw, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::PendingFile, op::shouldupdatedb::open_and_update_db}, workspace_absolute_path, write_file_entry};

pub async fn switch_to_commit(local_config: &mut LocalConfig, workspace_dir: &PathBuf, to_commit_id: &CommitId) -> Result<(), PVCSError> {
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::SwitchCommitError("You do not appear to be logged in".to_owned()));
    };

    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let workspace = get_workspace_from_rw(&workspace_db_rw)?;

    if PendingFile::has_any_rw(&workspace_db_rw)? {
        return Err(PVCSError::SwitchHasPendingChangesError);
    };

    let bearer_token = local_config.get_session_access_token(&user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    let db_r = db.r_transaction()?;

    let Some(to_commit) = Commit::get(&db_r, &to_commit_id)? else {
        return Err(PVCSError::SwitchCommitError(format!("Commit with {:?} not found", &to_commit_id)));
    };
    let Some(to_ancestry) = Ancestry::get_child(&db_r, &to_commit.root_file_id)? else {
        return Err(PVCSError::SwitchCommitError(format!("Ancestry with {:?} not found", &to_commit.root_file_id)));
    };
    let Some(to_path) = Path::get(&db_r, &to_commit.root_file_id)? else {
        return Err(PVCSError::SwitchCommitError(format!("Path with {:?} not found", &to_commit.root_file_id)));
    };

    let (from_commit, from_ancestry, from_path) = match workspace.working_parent {
        Parent::Branch(branch_id) => todo!(),
        Parent::Commit(from_commit_id) => {
            let Some(from_commit) = Commit::get(&db_r, &from_commit_id)? else {
                return Err(PVCSError::SwitchCommitError(format!("Ancestry with {:?} not found", &to_commit.root_file_id)));
            };
            let Some(from_ancestry) = Ancestry::get_child(&db_r, &from_commit.root_file_id)? else {
                return Err(PVCSError::SwitchCommitError(format!("Ancestry with {:?} not found", &from_commit.root_file_id)));
            };
            let Some(from_path) = Path::get(&db_r, &from_commit.root_file_id)? else {
                return Err(PVCSError::SwitchCommitError(format!("Path with {:?} not found", &from_commit.root_file_id)));
            };

            (from_commit, from_ancestry, from_path)
        },
    };

    println!(" ");
    println!(" ");
    println!(" ");
    println!("from_commit_id: {}", &from_commit.commit_id.0);
    println!("to_commit_id: {}", &to_commit.commit_id.0);
    println!("from_path: {}", &from_path.path);
    println!("to_path: {}", &to_path.path);

    let mut create = vec![];
    let mut delete = vec![];
    let mut change = vec![];
    find_diffs(&db_r, &mut create, &mut delete, &mut change, &from_ancestry, &to_ancestry)?;

    println!("create: {:?}", create);
    println!("delete: {:?}", delete);
    println!("change: {:?}", change);

    // Delete all created files and delete changed files
    {
        let mut join_set = JoinSet::new();
        for (commited_file, path) in delete {
            let path = path.clone();
            let workspace_dir = workspace_dir.clone();
            join_set.spawn(async move {
                let absolute_path = workspace_absolute_path(&workspace_dir, &path);
                println!("Deleting {:?}", absolute_path);
                if let Err(err) = delete_file_entry(absolute_path).await {
                    println!("{:?}", err);   
                }                
            });
        }
        for (_, path) in &change {
            let path = path.clone();
            let workspace_dir = workspace_dir.clone();
            join_set.spawn(async move {
                let absolute_path = workspace_absolute_path(&workspace_dir, &path);
                println!("Deleting {:?}", absolute_path);
                if let Err(err) = delete_file_entry(absolute_path).await {
                    println!("{:?}", err);   
                }  
            });
        }
        join_set.join_all().await;
    }

    // Re-add deleted files
    {
        let mut file_entries: HashMap<String, CommittedFile> = HashMap::new();
        for (commited_file, path) in &change
        {            
            file_entries.insert(path.clone(), commited_file.clone());
            let mut ancestries = vec![];
            let Some(ancestry) = Ancestry::get_child(&db_r, &commited_file.file_id)? else {
                return Err(PVCSError::SwitchCommitError(format!("Ancestry with {:?} not found", &commited_file.file_id)));
            };
            Ancestry::get_decendents(&db_r, &ancestry, &mut ancestries, true)?;
            for ancestry in ancestries {
                let Some(committed_file) = CommittedFile::get(&db_r, &ancestry.child_file_id)? else {
                    return Err(PVCSError::SwitchCommitError(format!("CommittedFile with {:?} not found", &ancestry.child_file_id)));
                };
                let Some(path) = Path::get(&db_r, &ancestry.child_file_id)? else {
                    return Err(PVCSError::SwitchCommitError(format!("Path with {:?} not found", &ancestry.child_file_id)));
                };  
                file_entries.insert(path.path, committed_file);
            }
        }
        
        let mut join_set = JoinSet::<Result<(), PVCSError>>::new();
        for (path, committed_file) in file_entries {
            let path = path.clone();
            let workspace_dir = workspace_dir.clone();
            join_set.spawn(async move {
                write_file_entry(
                    workspace_absolute_path(&workspace_dir, &path),
                    blobs_dir(&workspace_dir),
                    committed_file.entry,
                ).await
            });
        }
        join_set.join_all().await;
    }

    let mut new_workspace = workspace.clone();
    new_workspace.working_parent = Parent::Commit(to_commit_id.clone());

    workspace_db_rw.update(workspace, new_workspace)?;
    workspace_db_rw.commit()?;

    Ok(())
}
