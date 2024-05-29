use std::{io::ErrorKind, sync::Arc};

use atomic_take::AtomicTake;
use common::ipc::ipcmessage::IPCMessage;
use interprocess::local_socket::{traits::tokio::{Listener, Stream}, GenericNamespaced, ListenerOptions, ToNsName};
use tokio::{runtime::Handle, sync::{broadcast::Sender, oneshot}};

use crate::{appmessage::AppMessage, db::databaserequestmessage::DatabaseRequestMessage};

use super::{IPCReceiver, IPCSender};

pub async fn init(rt: Handle, tx: Sender<AppMessage>) -> Result<(), std::io::Error> {
	let printname = "example.sock";
	let name = printname.to_ns_name::<GenericNamespaced>()?;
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
Error: could not start server because the socket file is occupied. Please check if {printname}
is in use by another process and try again."
			);
			return Err(e.into());
		}
		x => x?,
	};

	let conn = match listener.accept().await {
		Ok(c) => c,
		Err(e) => {
			eprintln!("There was an error with an incoming connection: {e}");
			return Err(e);
		}
	};
	
	let (socket_rx, socket_tx) = conn.split();

	let (conn, _tx, mut rx): (_, IPCSender, IPCReceiver) =
		remoc::Connect::io(remoc::Cfg::default(), socket_rx, socket_tx)
		.await.unwrap();
	rt.spawn(conn);

	loop {
		let msg = rx.recv().await; {
			match msg {
				Ok(msg) => if let Some(msg) = msg {
					match msg {
						IPCMessage::WorkspaceNameRequest { responder } => {
							let (response_tx, response_rx) = oneshot::channel();
							tx.send(AppMessage::DatabaseRequest(DatabaseRequestMessage::GetWorkspaceName{
								responder: Arc::new(AtomicTake::new(response_tx))
							})).unwrap();
							
							let res = response_rx.await.unwrap().unwrap();
							let _ = responder.send(res);
						},
					}
				},
				Err(err) => {
					eprintln!("{}", err);
					continue;
				}
			}
		}		
	}

	Ok(())
}
