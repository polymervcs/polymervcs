use std::path::PathBuf;

use common::{ipc::{workspacewatcheripcmessage::WorkspaceWatcherIPCMessage, WorkspaceWatcherIPCReceiver, WorkspaceWatcherIPCSender}, localconfig::localconfig, pvcserror::PVCSError};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

pub async fn watch(workspace_path: PathBuf, mut ipc_tx: WorkspaceWatcherIPCSender) -> Result<(), PVCSError> {
    
    let (tx, mut rx) = mpsc::channel(16);
    let mut watcher = RecommendedWatcher::new(
        move |res| { let _ = tx.try_send(res); },
        notify::Config::default(),
    )?;
    watcher.watch(workspace_path.as_path(), RecursiveMode::Recursive)?;

    async fn send_update(ipc_tx: &mut WorkspaceWatcherIPCSender) -> Result<(), PVCSError> {
        let _ = ipc_tx.send(WorkspaceWatcherIPCMessage::Updated).await;
        Ok(())
    }

    while let Some(res) = rx.recv().await {
        match res {
            Ok(event) => match event.kind {
                EventKind::Create(_) => send_update(&mut ipc_tx).await?,
                EventKind::Modify(_) => send_update(&mut ipc_tx).await?,
                EventKind::Remove(_) => send_update(&mut ipc_tx).await?,
                _ => ()
            },
            Err(e) => println!("watch error: {:?}", e),
        }
    }

    Ok(())   
}

pub async fn receive(mut ipc_rx: WorkspaceWatcherIPCReceiver, config_path: PathBuf) {
    while let Ok(Some(msg)) = ipc_rx.recv().await {
        match msg {
            WorkspaceWatcherIPCMessage::Added(workspace_path) => add_workspace(config_path.clone(), workspace_path).unwrap(),
            _ => ()
        }
    }
}

fn add_workspace(config_path: PathBuf, workspace_path: PathBuf) -> Result<(), PVCSError>{
    let mut config = localconfig::read(&config_path)?;
    config.workspaces.insert(workspace_path);
    localconfig::write(&config_path, &config)
}