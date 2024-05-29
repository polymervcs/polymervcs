use std::sync::Arc;

use common::ipc::ipcmessage::IPCMessage;
use remoc::{codec, rch};
use tokio::sync::RwLock;

use crate::IPCSender;

pub async fn get_workspace_name(ipc_sender: Arc<RwLock<IPCSender>>) -> String {
    let (result_tx, result_rx) = rch::oneshot::channel::<String, codec::Bincode>();
    let mut tx = ipc_sender.write().await;
    tx.send(IPCMessage::WorkspaceNameRequest { responder: result_tx }).await.unwrap();
    result_rx.await.unwrap()
}
