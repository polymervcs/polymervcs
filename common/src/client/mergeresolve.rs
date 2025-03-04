use std::{io::BufRead, path::PathBuf};

use duct::cmd;
use native_db::{transaction::RTransaction, Database};
use relative_path::RelativePathBuf;
use tokio::fs::{create_dir_all, remove_dir_all, write};
use uuid::Uuid;

use crate::{db::{self, file::{FileEntry, FileId}}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, to_bytes, workspace::{activemerge::ActiveMerge, workspace::Workspace}};

pub async fn merge_resolve<'a>(current_dir: &RelativePathBuf, db_path: &RelativePathBuf, workspace_db_path: &RelativePathBuf, blobs_dir: &RelativePathBuf) -> Result<(), PVCSError> {
    let db = open_db(db_path)?;
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    
    let Some(active_merge) = &workspace.active_merge else {
        return Err(PVCSError::MergeResolveError("No active merge".to_owned()));
    };

    let Some(conflict) = active_merge.conflicts.last() else {
        println!("No conflicts in active merge");
        return Ok(());
    };

    let r = db.r_transaction()?;

    println!("Merge Resolution");
    println!("1) Keep current");
    println!("2) Replace with merging");
    println!("3) Run merge tool");
    println!("4) Cancel");

    let mut input = String::new();
    std::io::stdin().lock().read_line(&mut input)?;

    // match input.as_str() {
    //     "1" => {
    //         write_file(&r, blobs_dir, &conflict.from, current_dir).await?;
    //         pop_conflict(&workspace_db, active_merge, &workspace)?;
    //     },
    //     "2" => {
    //         write_file(&r, blobs_dir, &conflict.to, current_dir).await?;
    //         pop_conflict(&workspace_db, active_merge, &workspace)?;
    //     },
    //     "3" => {
    //         let config = LocalConfig::read(&LocalConfig::path())?;
    //         let Some(merge_tool) = config.merge_tool else {
    //             return Err(PVCSError::MergeResolveError("Merge tool not set in config".to_owned()));
    //         };
            
    //         let temp_dir = std::env::temp_dir().join(Uuid::now_v7().to_string());
            
    //         let (from_path, to_path, ancestor_path) = tokio::join!(
    //             write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.from),
    //             write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.to),
    //             write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.ancestor)
    //         );

    //         let from_path = from_path?.canonicalize().unwrap();
    //         let to_path = to_path?.canonicalize().unwrap();
    //         let ancestor_path = ancestor_path?.canonicalize().unwrap();
            
    //         let _output = cmd!(merge_tool.path, from_path.to_str().unwrap(), ancestor_path.to_str().unwrap(), to_path.to_str().unwrap())
    //             .dir(std::env::current_dir().unwrap())
    //             .run()?;

    //         remove_dir_all(temp_dir).await?;
    //     },
    //     "4" => (),
    //     _ => { return Err(PVCSError::MergeResolveError("Invalid option".to_owned()));}
    // }

    Ok(())
}

fn pop_conflict<'a>(workspace_db: &Database<'a>, active_merge: &ActiveMerge, workspace: &Workspace) -> Result<(), PVCSError> {
    let mut new_active_merge = active_merge.clone();
    new_active_merge.conflicts.pop();
    let mut new_workspace = workspace.clone();
    new_workspace.active_merge = Some(new_active_merge);

    let workspace_rw = workspace_db.rw_transaction()?;
    workspace_rw.update(workspace.clone(), new_workspace)?;
    workspace_rw.commit()?;
    Ok(())
}

// async fn write_file<'a>(r: &RTransaction<'a>, blobs_dir: &PathBuf, file_id: &FileId, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
//     let Some((committed_file, ancestry)) = file_id.get_committed_file_and_ancestry(r)? else {
//         return Err(PVCSError::MergeResolveError("".to_owned()));
//     };
    
//     let FileEntry::File(blobs) = committed_file.entry else {
//         return Err(PVCSError::MergeResolveError("file is a directory".to_owned()));
//     };

//     write(workspace_dir.join(ancestry.path), to_bytes(&blobs, blobs_dir)?).await?;
//     Ok(())
// }

// async fn write_temp_file<'a>(r: &RTransaction<'a>, blobs_dir: &PathBuf, temp_dir: &PathBuf, file_id: &FileId) -> Result<PathBuf, PVCSError>{
//     let Some((committed_file, ancestry)) = file_id.get_committed_file_and_ancestry(r)? else {
//         return Err(PVCSError::MergeResolveError("".to_owned()));
//     };
    
//     let FileEntry::File(blobs) = committed_file.entry else {
//         return Err(PVCSError::MergeResolveError("file is a directory".to_owned()));
//     };

//     let bytes = to_bytes(&blobs, blobs_dir)?;
//     let path = temp_dir.join(format!("{}/", file_id.0.to_string())).join(ancestry.path);
    
//     create_dir_all(path.parent().unwrap()).await?;
//     write(&path, bytes).await?;

//     Ok(path)
// }