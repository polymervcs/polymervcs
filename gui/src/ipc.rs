use std::sync::Arc;

use common::{ipc::{self, workspacewatcheripcmessage::WorkspaceWatcherIPCMessage, WorkspaceWatcherIPCSender}, localconfig::localconfig};
use iced::{futures::SinkExt, subscription};

#[derive(Debug, Clone)]
pub enum IPCEvent {
    Connected(Arc<WorkspaceWatcherIPCSender>),
	WorkspaceUpdated
}

pub fn subscription() -> iced::Subscription<IPCEvent>{
	struct Connect;
	subscription::channel(
		std::any::TypeId::of::<Connect>(),
		100,
		|mut output| async move {
			let local_config_path = localconfig::path();
			let (conn, ipc_tx, mut ipc_rx) = match ipc::init_client(local_config_path).await {
				Ok((conn, ipc_tx, ipc_rx)) => (conn, ipc_tx, ipc_rx),
				Err(err) => {
					eprintln!("{:?}", err);
					eprintln!("Workspace-Watcher socket not found, skipping IPC initialization");
					iced::futures::future::pending().await
				},
			};
			tokio::spawn(conn);

			let _ = output.send(IPCEvent::Connected(Arc::new(ipc_tx)));

			loop {
				if let Ok(Some(msg)) = ipc_rx.recv().await {
					match msg {
						WorkspaceWatcherIPCMessage::Updated => {
							let _ = output.send(IPCEvent::WorkspaceUpdated);
						},
						_ => ()
					}					
				}
			}                
		}
	)
}
