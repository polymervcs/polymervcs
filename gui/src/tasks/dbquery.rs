use std::sync::Arc;

use common::{client::{findbranches::find_branches, findcommits::find_commits}, localconfig::localconfig::LocalConfig, workspace::op::{pending::{get_pending_comment, get_pending_files, update_pending_comment, update_pending_file_selection}, undo::undo}};
use iced::{futures::SinkExt, stream::channel, Task};

use crate::pvcsmessage::{DbQuery, DbResult, GetBrachesResult, GetCommitsResult, GetPendingCommentResult, GetPendingFilesResult, PVCSGUIMessage, UndoResult, UpdatePendingCommentResult, UpdatePendingFileSelectionResult};

pub fn task(msg: DbQuery) -> Task<PVCSGUIMessage> {
    match msg {
        DbQuery::GetCommits{ workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetCommits(GetCommitsResult::InProgress))).await;
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match find_commits(&local_config, &workspace_dir).await {
                    Ok(commits) => GetCommitsResult::GetCommits(commits),
                    Err(err) => {
                        eprintln!("find_commits: {:?}", err);
                        GetCommitsResult::Error(Arc::new(err))
                    } 
                };
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetCommits(result))).await;
            }))
        },
        DbQuery::GetBraches{ workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetBraches(GetBrachesResult::InProgress))).await;
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match find_branches(&local_config, &workspace_dir).await {
                    Ok(branches) => GetBrachesResult::GetBraches(branches),
                    Err(err) => {
                        eprintln!("find_branches: {:?}", err);
                        GetBrachesResult::Error(Arc::new(err))
                    } 
                };
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetBraches(result))).await;
            }))
        },
        DbQuery::GetPendingFiles { workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(GetPendingFilesResult::InProgress))).await;
                let result = match get_pending_files(&workspace_dir).await {
                    Ok(pending) => GetPendingFilesResult::GetPendingFiles(pending),
                    Err(err) => {
                        eprintln!("get_pending_files: {:?}", err);
                        GetPendingFilesResult::Error(Arc::new(err))
                    }
                };
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(result))).await;
            }))
        },
        DbQuery::UndoPendingFiles { workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::Undo(UndoResult::InProgress)));
                let result = undo(workspace_dir).await.map_err(|err| Arc::new(err));
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::Undo(UndoResult::Result(result)))).await;
            }))
        },
        DbQuery::UpdatePendingFileSelection { workspace_dir, selected, path } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::UpdatePendingFileSelection(UpdatePendingFileSelectionResult::InProgress)));
                let result = update_pending_file_selection(&workspace_dir, selected, path).await.map_err(|err| Arc::new(err));
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::UpdatePendingFileSelection(UpdatePendingFileSelectionResult::Result(result)))).await;
            }))
        },
        DbQuery::GetPendingComment { workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let result = match get_pending_comment(&workspace_dir).await {
                    Ok(comment) => GetPendingCommentResult::GetPendingComment(comment),
                    Err(err) => {
                        eprintln!("get_pending_comment: {:?}", err);
                        GetPendingCommentResult::Error(Arc::new(err))
                    }
                };
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetPendingComment(result))).await;
            }))
        },
        DbQuery::UpdatePendingComment { workspace_dir, new_comment } => {
            Task::stream(channel(1, move |mut output| async move {
                let result = update_pending_comment(&workspace_dir, new_comment).await.map_err(|err| Arc::new(err));
                let _ = output.send(PVCSGUIMessage::DbResult(DbResult::UpdatePendingComment(UpdatePendingCommentResult::Result(result)))).await;
            }))
        },
    }    
}