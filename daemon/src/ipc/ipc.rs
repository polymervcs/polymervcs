use common::ipc::ipcmessage::IPCMessage;
use interprocess::local_socket::{ tokio::prelude::*, GenericFilePath, GenericNamespaced, ListenerOptions,};
use tokio::{runtime::Handle, sync::broadcast::Sender};
use remoc::prelude::*;

use crate::appmessage::AppMessage;

use super::ops::workspace_name_request;

pub async fn init(rt: Handle, tx: Sender<AppMessage>) -> Result<(), std::io::Error> {
    let name = if GenericNamespaced::is_supported() {
		"example.sock".to_ns_name::<GenericNamespaced>()?
	} else {
		"/tmp/example.sock".to_fs_name::<GenericFilePath>()?
	};

	let mut listener = ListenerOptions::new().name(name).create_tokio()?;
	let socket = listener.accept().await.unwrap();
    let (socket_rx, socket_tx) = socket.split();

	let (conn, _tx, mut rx): (_, rch::base::Sender<()>, rch::base::Receiver<IPCMessage>) =
        remoc::Connect::io(remoc::Cfg::default(), socket_rx, socket_tx)
        .await.unwrap();
    tokio::spawn(conn);

    while let Some(msg) = rx.recv().await.unwrap() {
		match msg {
			IPCMessage::WorkspaceNameRequest { responder } => {
				let res = workspace_name_request(tx.clone());
				responder.send(res);
			} ,
		}
	}

    Ok(())
}
