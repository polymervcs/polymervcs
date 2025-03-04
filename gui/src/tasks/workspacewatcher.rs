use common::{workspace::op::{addfile::add_file, changefile::change_file, deletefile::delete_file}, workspace_relative_path, PVCS_ROOT_DIR};
use iced::Task;
use notify::{event::ModifyKind, EventKind};
use relative_path::RelativePathBuf;

use crate::{pvcsmessage::PVCSGUIMessage, watcher::WorkspaceWatcherEvent, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, msg: WorkspaceWatcherEvent) -> Task<PVCSGUIMessage> {
    match msg {
        WorkspaceWatcherEvent::Init(sender) => {
            gui.workspace_watcher = Some(sender);
            Task::done(PVCSGUIMessage::Refresh)
        },
        WorkspaceWatcherEvent::NotifyError(err) => {
            eprintln!("{}", err.to_string());
            Task::none()
        },
        WorkspaceWatcherEvent::File(workspace_dir, file_path, event_kind) => {
            let workspace_lock = gui.workspace_lock.clone();
            let workspace_lock = workspace_lock.try_lock();
            if workspace_lock.is_none() {
                // Ignore file changes when the workspace is locked
                // We're most likely undoing one or more files
                return Task::none();
            } 
        
            let relative_path = workspace_relative_path(&workspace_dir, &file_path);
            if relative_path.starts_with(PVCS_ROOT_DIR()) {
                return Task::none();
            }

            match event_kind {
                EventKind::Create(_) => Task::perform(async move {
                    match add_file(&workspace_dir, &file_path, relative_path).await {
                        Ok(_) => (),
                        Err(err) => {
                            eprintln!("{:?}", err);
                        }
                    }
                }, |_| PVCSGUIMessage::Refresh),
                EventKind::Modify(modify_kind) => match modify_kind {
                    ModifyKind::Any => Task::perform(async move {
                        match change_file(&workspace_dir, &file_path).await {
                            Ok(_) => (),
                            Err(err) => {
                                eprintln!("{:?}", err);
                            }
                        }
                    }, |_| PVCSGUIMessage::Refresh),
                    //ModifyKind::Metadata(metadata_kind) => todo!(),
                    //ModifyKind::Name(rename_mode) => todo!(),
                    _ => Task::none(),
                },
                EventKind::Remove(_) => Task::perform(async move {
                    match delete_file(&workspace_dir, &file_path).await {
                        Ok(_) => (),
                        Err(err) => {
                            eprintln!("{:?}", err);
                        }
                    }
                }, |_| PVCSGUIMessage::Refresh),
                _ => Task::none(),
            }
        },
    }
}