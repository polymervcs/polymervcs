use iced::Task;

use crate::{pvcsmessage::{DbResult, PVCSGUIMessage, UndoMessage}, views::workspace, widgets::{branches, commits, pendingchanges}, View, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, msg: DbResult) -> Task<PVCSGUIMessage> {
    match msg {
        DbResult::GetCommits(msg) => {
            let View::Workspace(workspace_view) = &mut gui.active_view else {
                return Task::none();
            };

            workspace_view.update(workspace::Message::Commits(commits::Message::GetCommitsResult(msg)))
        },
        DbResult::GetBraches(msg) => {    
                let View::Workspace(workspace_view) = &mut gui.active_view else {
                    return Task::none();
                };

                workspace_view.update(workspace::Message::Branches(branches::Message::GetBranchesResult(msg)))
            } ,
        DbResult::GetPendingFiles(result) => {
                let View::Workspace(workspace_view) = &mut gui.active_view else {
                    return Task::none();
                };

                workspace_view.update(workspace::Message::PendingChanges(pendingchanges::Message::GetPendingChangesResult(result)))
            },
        DbResult::GetPendingComment(result) => {
            let View::Workspace(workspace_view) = &mut gui.active_view else {
                return Task::none();
            };
            
            workspace_view.update(workspace::Message::PendingChanges(pendingchanges::Message::GetPendingCommentResult(result)))
        },
        DbResult::UpdatePendingFileSelection(msg) => {
            let View::Workspace(workspace_view) = &mut gui.active_view else {
                return Task::none();
            };
            
            workspace_view.update(workspace::Message::PendingChanges(pendingchanges::Message::UpdatePendingFileSelectionResult(msg)))
        },
        DbResult::UpdatePendingComment(result) => {
                let View::Workspace(workspace_view) = &mut gui.active_view else {
                    return Task::none();
                };

                workspace_view.update(workspace::Message::PendingChanges(pendingchanges::Message::UpdatePendingCommentResult(result)))
            },
        DbResult::Undo(result) => {
            let View::Workspace(workspace_view) = &mut gui.active_view else {
                return Task::none();
            };
            
            workspace_view.update(workspace::Message::Undo(UndoMessage::UndoResult(result)))
        },
    }
}