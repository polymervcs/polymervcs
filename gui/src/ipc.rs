use std::{io::ErrorKind, path::PathBuf};

use common::{ipc::{workspacewatcheripcmessage::WorkspaceWatcherIPCMessage, WorkspaceWatcherIPCReceiver, WorkspaceWatcherIPCSender}, vcerror::VCError};
use iced::{futures::SinkExt, subscription};
use interprocess::local_socket::{traits::tokio::{Listener, Stream}, GenericFilePath, ListenerOptions, ToFsName};

use crate::vcguimessage::VCGUIMessage;

pub fn subscription(workspace_path: &PathBuf) -> iced::Subscription<VCGUIMessage>{
	let workspace_path = workspace_path.clone();

	struct Connect;
	subscription::channel(
		std::any::TypeId::of::<Connect>(),
		100,
		|mut output| async move {
			let (_, mut ipc_rx) = init(&workspace_path).await.unwrap();

			loop {
				if let Ok(Some(msg)) = ipc_rx.recv().await {
					match msg {
						WorkspaceWatcherIPCMessage::Updated => {
							let _ = output.send(VCGUIMessage::WorkspaceUpdated);
						},
						_ => ()
					}					
				}
			}                
		}
	)
}

async fn init(workspace_path: &PathBuf) -> Result<(WorkspaceWatcherIPCSender, WorkspaceWatcherIPCReceiver), VCError> {
	let printname = workspace_path.join("workspace.sock");

	let name = printname.to_fs_name::<GenericFilePath>()?;
	let opts = ListenerOptions::new().name(name);

	let listener = match opts.create_tokio() {
		Err(e) if e.kind() == ErrorKind::AddrInUse => {
			// When a program that uses a file-type socket name terminates its socket server
			// without deleting the file, a "corpse socket" remains, which can neither be
			// connected to nor reused by a new listener. Normally, Interprocess takes care of
			// this on affected platforms by deleting the socket file when the listener is
			// dropped. (This is vulnerable to all sorts of races and thus can be disabled.)
			//
			// There are multiple ways this error can be handled, if it occurs, but when the
			// listener only comes from Interprocess, it can be assumed that its previous instance
			// either has crashed or simply hasn't exited yet. In this example, we leave cleanup
			// up to the user, but in a real application, you usually don't want to do that.
			eprintln!(
				"
Error: could not start server because the socket file is occupied. Please check if is in use by another process and try again."
			);
			return Err(e.into());
		}
		x => x?,
	};

	let conn = match listener.accept().await {
		Ok(c) => c,
		Err(e) => {
			eprintln!("There was an error with an incoming connection: {e}");
			return Err(VCError::IOError(e));
		}
	};
	
	let (socket_rx, socket_tx) = conn.split();

	let (conn, tx, rx): (_, WorkspaceWatcherIPCSender, WorkspaceWatcherIPCReceiver) =
		remoc::Connect::io(remoc::Cfg::default(), socket_rx, socket_tx)
		.await.unwrap();
	tokio::spawn(conn);

	Ok((tx, rx))
}