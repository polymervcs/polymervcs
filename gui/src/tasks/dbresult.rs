use iced::Task;

use crate::{pvcsmessage::{DbResult, PVCSGUIMessage, UndoMessage}, views::workspace, View, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, msg: DbResult) -> Task<PVCSGUIMessage> {
    match msg {
        DbResult::GetCommits(result) => {
            let Ok(get_commits_result) = result else {
                return Task::none();
            };

            let View::Workspace(workspace_view) = &mut gui.active_view else {
                return Task::none();
            };

            workspace_view.update(get_commits_result.into())
        },
        DbResult::GetBraches(result) => {    
                let Ok(get_branches_result) = result else {
                    return Task::none();
                };

                let View::Workspace(workspace_view) = &mut gui.active_view else {
                    return Task::none();
                };

                workspace_view.update(get_branches_result.into())
            } ,
        DbResult::GetPendingFiles(result) => {
                let Ok(get_pending_files_result) = result else {
                    return Task::none()
                };

                let View::Workspace(workspace_view) = &mut gui.active_view else {
                    return Task::none();
                };

                workspace_view.update(get_pending_files_result.into())
            },
        DbResult::UpdatePendingFileSelection(_) => Task::done(PVCSGUIMessage::Refresh),
        DbResult::GetPendingComment(result) => {
                let Ok(get_pending_comment_result) = result else {
                    return Task::none()
                };

                let View::Workspace(workspace_view) = &mut gui.active_view else {
                    return Task::none();
                };

                workspace_view.update(workspace::Message::SetPendingComment(get_pending_comment_result))
            },
        DbResult::UpdatePendingComment(result) => {
                let Ok(update_pending_comment_result) = result else {
                    return Task::none()
                };

                let View::Workspace(workspace_view) = &mut gui.active_view else {
                    return Task::none();
                };

                workspace_view.update(workspace::Message::SetPendingComment(update_pending_comment_result))
            },
        DbResult::Undo(result) => {
            let Ok(_) = result else {
                return Task::none()
            };

            let View::Workspace(workspace_view) = &mut gui.active_view else {
                return Task::none();
            };
            
            Task::done(PVCSGUIMessage::Refresh)
        },
    }
}