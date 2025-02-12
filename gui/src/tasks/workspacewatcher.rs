use common::workspace::op::{addfile::add_file, deletefile::delete_file};
use iced::Task;
use notify::EventKind;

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
            match event_kind {
                EventKind::Create(_) => Task::perform(async move {
                    add_file(&workspace_dir, &file_path).await
                }, |_| PVCSGUIMessage::Refresh),
                // EventKind::Modify(modify_kind) => match modify_kind {
                //     ModifyKind::Data(data_change) => todo!(),
                //     ModifyKind::Metadata(metadata_kind) => todo!(),
                //     ModifyKind::Name(rename_mode) => todo!(),
                //     _ => Task::none(),
                // },
                EventKind::Remove(_) => Task::perform(async move {
                    delete_file(&workspace_dir, &file_path).await
                }, |_| PVCSGUIMessage::Refresh),
                _ => Task::none(),
            }
        },
    }
}