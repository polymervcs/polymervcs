use std::sync::Arc;

use common::{client::{findbranches::find_branches, findcommits::find_commits}, localconfig::localconfig::LocalConfig, workspace::op::{pending::{get_pending_comment, get_pending_files, update_pending_comment, update_pending_file_selection}, undo::undo}};
use iced::{futures::SinkExt, stream::channel, Task};

use crate::{pvcsmessage::{DbQuery, DbResult, GetBrachesResult, GetCommitsResult, GetPendingFilesResult, PVCSGUIMessage}, PVCSGUI};

pub fn task(msg: DbQuery) -> Task<PVCSGUIMessage> {
    match msg {
        DbQuery::GetCommits{ workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetCommits(Ok(GetCommitsResult::InProgress)))).await;
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match find_commits(&local_config, &workspace_dir).await {
                    Ok(commits) => PVCSGUIMessage::DbResult(DbResult::GetCommits(Ok(GetCommitsResult::GetCommits(commits)))),
                    Err(err) => {
                        eprintln!("find_commits: {:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetCommits(Err(Arc::new(err))))
                    } 
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::GetBraches{ workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetBraches(Ok(GetBrachesResult::InProgress)))).await;
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match find_branches(&local_config, &workspace_dir).await {
                    Ok(branches) => PVCSGUIMessage::DbResult(DbResult::GetBraches(Ok(GetBrachesResult::GetBraches(branches)))),
                    Err(err) => {
                        eprintln!("find_branches: {:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetBraches(Err(Arc::new(err))))
                    } 
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::GetPendingFiles { workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Ok(GetPendingFilesResult::InProgress)))).await;
                let result = match get_pending_files(&workspace_dir).await {
                    Ok(pending) => PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Ok(GetPendingFilesResult::GetPendingFiles(pending)))),
                    Err(err) => {
                        eprintln!("get_pending_files: {:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::UndoPendingFiles { workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let result = match undo(workspace_dir).await {
                    Ok(_) => PVCSGUIMessage::DbResult(DbResult::Undo(Ok(()))),
                    Err(err) => {
                        eprintln!("undo: {:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::Undo(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::UpdatePendingFileSelection { workspace_dir, selected, path } => {
            Task::stream(channel(1, move |mut output| async move {
                let result = match update_pending_file_selection(&workspace_dir, selected, path).await {
                    Ok(_) => PVCSGUIMessage::DbResult(DbResult::UpdatePendingFileSelection(Ok(()))),
                    Err(err) => {
                        eprintln!("update_pending_file_selection: {:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::UpdatePendingFileSelection(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::GetPendingComment { workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let result = match get_pending_comment(&workspace_dir).await {
                    Ok(comment) => PVCSGUIMessage::DbResult(DbResult::GetPendingComment(Ok(comment))),
                    Err(err) => {
                        eprintln!("get_pending_comment: {:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::GetPendingComment(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
        DbQuery::UpdatePendingComment { workspace_dir, new_comment: new } => {
            Task::stream(channel(1, move |mut output| async move {
                let result = match update_pending_comment(&workspace_dir, new).await {
                    Ok(new) => PVCSGUIMessage::DbResult(DbResult::UpdatePendingComment(Ok(new))),
                    Err(err) => {
                        eprintln!("update_pending_comment: {:?}", err);
                        PVCSGUIMessage::DbResult(DbResult::UpdatePendingComment(Err(Arc::new(err))))
                    }
                };
                let _ = output.send(result).await;
            }))
        },
    }    
}