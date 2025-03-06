use std::sync::Arc;

use common::{blobs_dir, client::{findbranches::find_branches, findcommits::find_commits}, db_path, localconfig::localconfig::LocalConfig, workspace::op::{pending::{get_pending_comment, get_pending_files, update_pending_comment, update_pending_file_selection}, undo::undo}, workspace_db_path};
use iced::{futures::SinkExt, stream::channel, Task};

use crate::{pvcsmessage::{DbQuery, DbResult, GetBrachesResult, GetCommitsResult, GetPendingFilesResult, PVCSGUIMessage}, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, msg: DbQuery) -> Task<PVCSGUIMessage> {
    match msg {
        DbQuery::GetCommits{ workspace_dir } => {
            let workspace_lock = gui.workspace_lock.clone();
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetCommits(Ok(GetCommitsResult::InProgress)))).await;
                let mut _workspace_lock = workspace_lock.lock().await;
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let db_path = db_path(&workspace_dir);
                let workspace_db_path = workspace_db_path(&workspace_dir);
                let blobs_dir = blobs_dir(&workspace_dir);
                let result = match find_commits(&local_config, &db_path, &workspace_db_path, &blobs_dir).await {
                    Ok(commits) => PVCSGUIMessage::DbResult(DbResult::GetCommits(Ok(GetCommitsResult::GetCommits(commits)))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetCommits(Err(Arc::new(err))))
                    } 
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::GetBraches{ workspace_dir } => {
            let workspace_lock = gui.workspace_lock.clone();
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetBraches(Ok(GetBrachesResult::InProgress)))).await;
                let mut _workspace_lock = workspace_lock.lock().await;
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let db_path = db_path(&workspace_dir);
                let workspace_db_path = workspace_db_path(&workspace_dir);
                let blobs_dir = blobs_dir(&workspace_dir);
                let result = match find_branches(&local_config, &db_path, &workspace_db_path, &blobs_dir).await {
                    Ok(branches) => PVCSGUIMessage::DbResult(DbResult::GetBraches(Ok(GetBrachesResult::GetBraches(branches)))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetBraches(Err(Arc::new(err))))
                    } 
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::GetPendingFiles { workspace_dir } => {
            let workspace_lock = gui.workspace_lock.clone();
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Ok(GetPendingFilesResult::InProgress)))).await;
                let mut _workspace_lock = workspace_lock.lock().await;
                let result = match get_pending_files(&workspace_dir).await {
                    Ok(pending) => PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Ok(GetPendingFilesResult::GetPendingFiles(pending)))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::UndoPendingFiles { workspace_dir } => {
            let workspace_lock = gui.workspace_lock.clone();
            Task::stream(channel(1, move |mut output| async move {
                let mut _workspace_lock = workspace_lock.lock().await;
                let result = match undo(workspace_dir).await {
                    Ok(_) => PVCSGUIMessage::DbResult(DbResult::Undo(Ok(()))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::Undo(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::UpdatePendingFileSelection { workspace_dir, selected, path } => {
            let workspace_lock = gui.workspace_lock.clone();
            Task::stream(channel(1, move |mut output| async move {
                let mut _workspace_lock = workspace_lock.lock().await;
                let result = match update_pending_file_selection(&workspace_dir, selected, path).await {
                    Ok(_) => PVCSGUIMessage::DbResult(DbResult::UpdatePendingFileSelection(Ok(()))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::UpdatePendingFileSelection(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::GetPendingComment { workspace_dir } => {
            let workspace_lock = gui.workspace_lock.clone();
            Task::stream(channel(1, move |mut output| async move {
                let mut _workspace_lock = workspace_lock.lock().await;
                let result = match get_pending_comment(&workspace_dir).await {
                    Ok(comment) => PVCSGUIMessage::DbResult(DbResult::GetPendingComment(Ok(comment))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetPendingComment(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::UpdatePendingComment { workspace_dir, new_comment: new } => {
            let workspace_lock = gui.workspace_lock.clone();
            Task::stream(channel(1, move |mut output| async move {
                let mut _workspace_lock = workspace_lock.lock().await;
                let result = match update_pending_comment(&workspace_dir, new).await {
                    Ok(new) => PVCSGUIMessage::DbResult(DbResult::UpdatePendingComment(Ok(new))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::UpdatePendingComment(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
    }    
}