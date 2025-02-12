use iced::Task;

use crate::{pvcsmessage::{DbResult, PVCSGUIMessage}, View, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, msg: DbResult) -> Task<PVCSGUIMessage> {
    match msg {
        DbResult::GetBraches(result) => {                    
            match result {
                Ok(get_branches_result) => {
                    let View::Workspace(workspace_view) = &mut gui.active_view else {
                        return Task::none();
                    };

                    workspace_view.update(get_branches_result.into())
                },
                Err(err) => {
                    eprintln!("{}", err.to_string());
                    Task::none()
                },
            }
        } ,
        DbResult::GetPendingFiles(result) => {
            match result {
                Ok(get_pending_files_result) => {
                    let View::Workspace(workspace_view) = &mut gui.active_view else {
                        return Task::none();
                    };

                    workspace_view.update(get_pending_files_result.into())
                },
                Err(err) => {
                    eprintln!("{}", err.to_string());
                    Task::none()
                },
            }
        },
    }
}