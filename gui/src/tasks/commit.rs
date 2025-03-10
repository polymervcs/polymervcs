use std::sync::Arc;

use common::{client::commit::commit, localconfig::localconfig::LocalConfig};
use iced::{futures::SinkExt, stream::channel, Task};

use crate::{pvcsmessage::{CommitMessage, PVCSGUIMessage, ViewMessage}, views::workspace::Message, watcher::WorkspaceWatcherMessage};

pub fn task(msg: CommitMessage) -> Task<PVCSGUIMessage> {
    match msg {
        CommitMessage::Commit { comment, workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::Commit(CommitMessage::InProgress)).await;
                let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Disable));
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match commit(&local_config, comment, &workspace_dir).await {
                    Ok(_) => PVCSGUIMessage::Commit(CommitMessage::Result(Ok(()))),
                    Err(err) => {
                        eprintln!("{:?}", err);
                        PVCSGUIMessage::Commit(CommitMessage::Result(Err(Arc::new(err))))
                    },
                };

                let _ = output.send(PVCSGUIMessage::WorkspaceWatcherMessage(WorkspaceWatcherMessage::Enable(workspace_dir)));
                let _ = output.send(result).await;
            }))
        },
        _ => Task::done(PVCSGUIMessage::View(ViewMessage::Workspace(Message::Commit(msg)))),
    }
}