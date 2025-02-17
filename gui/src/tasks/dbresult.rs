use iced::Task;

use crate::{pvcsmessage::{DbResult, PVCSGUIMessage}, View, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, msg: DbResult) -> Task<PVCSGUIMessage> {
    match msg {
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
        DbResult::UpdatePendingFileSelection(_) => Task::done(PVCSGUIMessage::Refresh)
    }
}