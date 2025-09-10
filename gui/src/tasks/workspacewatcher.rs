use common::{workspace::op::{addfile::add_file, changefile::change_file, deletefile::delete_file, renamefile::rename_file}, workspace_relative_path, PVCS_ROOT_DIR};
use iced::{futures::SinkExt, stream::channel, Task};
use notify::{event::{ModifyKind, RenameMode}, EventKind};

use crate::{pvcsmessage::PVCSGUIMessage, watcher::{WorkspaceWatcherEvent, WorkspaceWatcherMessage}, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, evt: WorkspaceWatcherEvent) -> Task<PVCSGUIMessage> {
    match evt {
        WorkspaceWatcherEvent::Enable(sender) => {
            gui.workspace_watcher = Some(sender);
            Task::done(PVCSGUIMessage::Refresh)
        },
        WorkspaceWatcherEvent::Disable => {
            gui.workspace_watcher = None;
            Task::done(PVCSGUIMessage::Refresh)
        }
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
                EventKind::Create(_) => Task::stream(channel(1, move |mut output| async move {
                    let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Disable)).await;
                    match add_file(&workspace_dir, &file_path, relative_path).await {
                        Ok(_) => (),
                        Err(err) => {
                            eprintln!("{:?}", err);
                        }
                    }
                    let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Enable(workspace_dir))).await;
                    let _ = output.send(PVCSGUIMessage::Refresh).await;
                })),
                EventKind::Modify(modify_kind) => match modify_kind {
                    ModifyKind::Any => Task::stream(channel(1, move |mut output| async move {
                        let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Disable)).await;
                        match change_file(&workspace_dir, &file_path).await {
                            Ok(_) => (),
                            Err(err) => {
                                eprintln!("{:?}", err);
                            }
                        }
                        let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Enable(workspace_dir))).await;
                        let _ = output.send(PVCSGUIMessage::Refresh).await;
                    })),
                    ModifyKind::Name(rename_mode) => match rename_mode {
                        RenameMode::To => {
                            let in_progress_rename = gui.in_progress_rename.as_ref().expect("In Progress Rename doesn't exist yet").clone();
                            gui.in_progress_rename = None;
                            Task::stream(channel(1, move |mut output| async move {
                                let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Disable));
                                match rename_file(&workspace_dir, &in_progress_rename, relative_path).await {
                                    Ok(_) => (),
                                    Err(err) => {
                                        eprintln!("{:?}", err);
                                    }
                                }
                                let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Enable(workspace_dir))).await;
                                let _ = output.send(PVCSGUIMessage::Refresh).await;
                            }))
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
                EventKind::Remove(_) => Task::stream(channel(1, move |mut output| async move {
                    let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Disable)).await;
                    match delete_file(&workspace_dir, &file_path).await {
                        Ok(_) => (),
                        Err(err) => {
                            eprintln!("{:?}", err);
                        }
                    }
                    let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Enable(workspace_dir))).await;
                    let _ = output.send(PVCSGUIMessage::Refresh).await;
                })),
                _ => Task::none(),
            }
        },
    }
}