use std::path::PathBuf;

use duct::cmd;
use native_db::{transaction::RTransaction, Builder};
use tokio::fs::{create_dir_all, remove_dir_all, write};
use uuid::Uuid;

use crate::{db::{file::{FileEntry, FileId}, get_committed, to_bytes, MODELS}, localconfig::localconfig, pvcserror::PVCSError, workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn merge_resolve(db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;
    let workspace_r = workspace_db.r_transaction()?;

    let Some(workspace) = workspace_r.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::MergeResolveError("Active workspace does not exist".to_owned()));
    };

    let Some(active_merge) = workspace.active_merge else {
        return Err(PVCSError::MergeResolveError("No active merge".to_owned()));
    };

    let Some(conflict) = active_merge.conflicts.first() else {
        println!("No conflicts in active merge");
        return Ok(());
    };

    let config = localconfig::read(&localconfig::path())?;
    let Some(merge_tool) = config.merge_tool else {
        return Err(PVCSError::MergeResolveError("Merge tool not set in config".to_owned()));
    };    

    let db = Builder::new().open(&MODELS, db_path)?;
    let r = db.r_transaction()?;
    
    let temp_dir = std::env::temp_dir().join(Uuid::now_v7().to_string());
    
    let (from_path, to_path, ancestor_path) = tokio::join!(
        write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.from),
        write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.to),
        write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.ancestor)
    );

    let from_path = from_path?.canonicalize().unwrap();
    let to_path = to_path?.canonicalize().unwrap();
    let ancestor_path = ancestor_path?.canonicalize().unwrap();
    
    let _output = cmd!(merge_tool.path, from_path.to_str().unwrap(), ancestor_path.to_str().unwrap(), to_path.to_str().unwrap())
        .dir(std::env::current_dir().unwrap())
        .run()?;

    remove_dir_all(temp_dir).await?;
    Ok(())
}

async fn write_temp_file<'a>(r: &RTransaction<'a>, blobs_dir: &PathBuf, temp_dir: &PathBuf, file_id: &FileId) -> Result<PathBuf, PVCSError>{
    let Some((committed_file, ancestry)) = get_committed(r, file_id)? else {
        return Err(PVCSError::MergeResolveError("".to_owned()));
    };
    
    let FileEntry::File(blobs) = committed_file.entry else {
        return Err(PVCSError::MergeResolveError("file is a directory".to_owned()));
    };

    let bytes = to_bytes(&blobs, blobs_dir)?;
    let path = temp_dir.join(format!("{}/", file_id.0.to_string())).join(ancestry.path);
    
    create_dir_all(path.parent().unwrap()).await?;
    write(&path, bytes).await?;

    Ok(path)
}