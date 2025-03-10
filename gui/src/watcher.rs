use std::{path::PathBuf, sync::Arc};

use common::localconfig::localconfig::LocalConfig;
use iced::{futures::{channel::mpsc::{self, Sender}, SinkExt, Stream, StreamExt}, stream::channel};
use notify::{Config, EventKind, ReadDirectoryChangesWatcher, RecommendedWatcher, RecursiveMode, Watcher};
use path_slash::PathBufExt;

#[derive(Debug, Clone)]
pub enum ConfigEvent {
    NotifyError(Arc<notify::Error>),
    Updated,
}

#[derive(Debug, Clone)]
pub enum WorkspaceWatcherMessage {
    Enable(PathBuf),
    Disable,
}

#[derive(Debug, Clone)]
pub enum WorkspaceWatcherEvent {
    Enable(Sender<WorkspaceWatcherMessage>),
    Disable,
    NotifyError(Arc<notify::Error>),
    File(PathBuf, PathBuf, EventKind),
}

pub fn watch_local_config() -> impl Stream<Item = ConfigEvent> {
    channel(4, move |mut output| async move {
        let (mut notify_tx, mut notify_rx) = mpsc::channel(4);
        let mut config_watcher = RecommendedWatcher::new(
            move |res| { iced::futures::executor::block_on( async {
                    let _ = notify_tx.send(res).await;
                })
            }, Config::default()
        ).unwrap();
        let _ = config_watcher.watch(&LocalConfig::path(), RecursiveMode::NonRecursive);

        loop { match notify_rx.select_next_some().await {
            Ok(_) => {
                let _ = output.send(ConfigEvent::Updated).await;
            },
            Err(err) =>{
                let _ = output.send(ConfigEvent::NotifyError(err.into())).await;
            },
        }}
    })
}

pub fn watch_workspace() -> impl Stream<Item = WorkspaceWatcherEvent> {
    channel(128, move |mut output| async move {
        let mut state: Option<ReadDirectoryChangesWatcher> = None;

        let (tx, mut rx) = mpsc::channel(4);
        let _ = output.send(WorkspaceWatcherEvent::Enable(tx)).await;      

        fn init(output: &Sender<WorkspaceWatcherEvent>, workspace_dir: PathBuf) -> ReadDirectoryChangesWatcher {
            let mut notify_output = output.clone();
            let workspace_dir_inner = workspace_dir.clone();
            let mut workspace_watcher = RecommendedWatcher::new(
                move |res: Result<notify::Event, notify::Error>| { iced::futures::executor::block_on( async {
                    match res {
                        Ok(e) => for path in e.paths {
                            let _ = notify_output.send(WorkspaceWatcherEvent::File(workspace_dir_inner.clone(), PathBuf::from(String::from(path.to_slash_lossy())), e.kind)).await;                            
                        },
                        Err(err) => {
                            let _ = notify_output.send(WorkspaceWatcherEvent::NotifyError(err.into())).await;
                        },
                    }})
                }, Config::default()
            ).unwrap();

            let _ = workspace_watcher.watch(&workspace_dir, RecursiveMode::Recursive);
            workspace_watcher
        }

        loop { match state {
            Some(watcher) => match rx.select_next_some().await {
                WorkspaceWatcherMessage::Enable(workspace_dir) => {
                    drop(watcher);
                    state = Some(init(&output, workspace_dir))
                },
                WorkspaceWatcherMessage::Disable => {
                    drop(watcher);
                    state = None;
                },
            },
            None => match rx.select_next_some().await {
                WorkspaceWatcherMessage::Enable(workspace_dir) => {
                    state = Some(init(&output, workspace_dir))
                },
                WorkspaceWatcherMessage::Disable => continue,
            },
        }}       
    })
}
