use common::{workspace::op::{addfile::add_file, changefile::change_file, deletefile::delete_file, renamefile::rename_file}, workspace_relative_path, PVCS_ROOT_DIR};
use iced::Task;
use notify::{event::{ModifyKind, RenameMode}, EventKind};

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
            let relative_path = workspace_relative_path(&workspace_dir, &file_path).to_str().unwrap().to_string();
            if relative_path.starts_with(PVCS_ROOT_DIR) {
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
                    ModifyKind::Name(rename_mode) => match rename_mode {
                        RenameMode::To => {
                            let in_progress_rename = gui.in_progress_rename.as_ref().expect("In Progress Rename doesn't exist yet").clone();
                            gui.in_progress_rename = None;
                            Task::perform(async move {
                                match rename_file(workspace_dir, in_progress_rename, relative_path).await {
                                    Ok(_) => (),
                                    Err(err) => {
                                        eprintln!("{:?}", err);
                                    }
                                }
                            }, |_| PVCSGUIMessage::Refresh)
                        },
                        RenameMode::From => {
                            assert!(gui.in_progress_rename.is_none());
                            gui.in_progress_rename = Some(relative_path);
                            Task::none()
                        },
                        _ => Task::none(),
                    },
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