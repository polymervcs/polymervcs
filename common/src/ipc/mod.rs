pub mod workspacewatcheripcmessage;

use std::path::PathBuf;

use interprocess::local_socket::{
	tokio::{prelude::*, Stream},
	GenericFilePath, GenericNamespaced, ListenerOptions, Name,
};
use workspacewatcheripcmessage::WorkspaceWatcherIPCMessage;

use crate::pvcserror::PVCSError;

pub type WorkspaceIPCConnec<'transport> = remoc::Connect<'transport, std::io::Error, std::io::Error>;
pub type WorkspaceWatcherIPCSender = remoc::rch::base::Sender<WorkspaceWatcherIPCMessage, remoc::codec::Bincode>;
pub type WorkspaceWatcherIPCReceiver = remoc::rch::base::Receiver<WorkspaceWatcherIPCMessage, remoc::codec::Bincode>;

pub async fn init_server<'transport>(workspace_path: &PathBuf) -> Result<(WorkspaceIPCConnec<'transport>, WorkspaceWatcherIPCSender, WorkspaceWatcherIPCReceiver), PVCSError> {
	let printname = get_socket_name(workspace_path)?;
	
	let opts = ListenerOptions::new().name(printname);

	let listener = match opts.create_tokio() {
		Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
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
			return Err(PVCSError::IOError(e));
		}
	};
	
	let (socket_rx, socket_tx) = conn.split();

	let (conn, tx, rx): (_, _, _) =
		remoc::Connect::io(remoc::Cfg::default(), socket_rx, socket_tx)
		.await.unwrap();

	Ok((conn, tx, rx))
}

pub async fn init_client<'transport>(path: &PathBuf) -> Result<(WorkspaceIPCConnec<'transport>, WorkspaceWatcherIPCSender, WorkspaceWatcherIPCReceiver), PVCSError> {
	let printname = get_socket_name(path)?;

	let conn = Stream::connect(printname).await?;
	let (socket_rx, socket_tx) = conn.split();

	let (conn, tx, rx): (_, _, _) =
		remoc::Connect::io(remoc::Cfg::default(), socket_rx, socket_tx)
		.await.unwrap();

	Ok((conn, tx, rx))
}

fn get_socket_name(path: &PathBuf) -> Result<Name, PVCSError> {
	let socket_name = if GenericNamespaced::is_supported() {
		path.to_str().unwrap().to_ns_name::<GenericNamespaced>()?
	} else {
		format!("/tmp/{:?}", path.to_str().unwrap()).to_fs_name::<GenericFilePath>()?
	};

	Ok(socket_name)
}