use std::path::PathBuf;

use common::ipc::{workspacewatcheripcmessage::WorkspaceWatcherIPCMessage, WorkspaceWatcherIPCSender};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::{error::Error, ipc};

pub async fn watch(workspace_path: PathBuf) -> Result<(), Error> {
    let (mut ipc_tx, _) = ipc::init(&workspace_path).await?;
    
    let (tx, mut rx) = mpsc::channel(16);
    let mut watcher = RecommendedWatcher::new(
        move |res| { let _ = tx.try_send(res); },
        notify::Config::default(),
    )?;
    watcher.watch(workspace_path.as_path(), RecursiveMode::Recursive)?;

    while let Some(res) = rx.recv().await {
        match res {
            Ok(event) => match event.kind {
                EventKind::Create(_) => handle(&mut ipc_tx).await?,
                EventKind::Modify(_) => handle(&mut ipc_tx).await?,
                EventKind::Remove(_) => handle(&mut ipc_tx).await?,
                _ => ()
            },
            Err(e) => println!("watch error: {:?}", e),
        }
    }

    Ok(())   
}

async fn handle(ipc_tx: &mut WorkspaceWatcherIPCSender) -> Result<(), Error> {
    let _ = ipc_tx.send(WorkspaceWatcherIPCMessage::WorkspaceUpdated).await;
    Ok(())
}