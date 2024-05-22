use std::sync::Arc;

use crate::{appmessage::AppMessage};

use atomic_take::AtomicTake;
use common::vcerror::VCError;
use tokio::sync::{broadcast::Sender, oneshot};
use tray_item::{IconSource, TrayItem};

pub async fn init(tx: Sender<AppMessage>) {    
    let mut tray = TrayItem::new("Version Control", IconSource::Resource("systray")).unwrap();

    let inner_tx = tx.clone();
    tray.add_menu_item(
        "Quit", move || {  inner_tx.send(AppMessage::Quit).unwrap(); }
    ).unwrap();

    let inner_tx = tx.clone();
    tray.add_menu_item(
        "Commit", move || { 
            let (response_tx, response_rx) = oneshot::channel();
            inner_tx.send(AppMessage::Commit {
                responder: Arc::new(AtomicTake::new(response_tx)),
            }).unwrap();

            match response_rx.blocking_recv().unwrap() {
                Ok(_) => (),
                Err(err) => match err {
                    VCError::CommitError(err) => {
                        eprint!("{}", err);
                    },
                    VCError::DatabaseError(err) => {
                        eprint!("{}", err);
                    },
                    VCError::VFSError(err) => {
                        eprint!("{}", err);
                    },
                }
            };
        }
    ).unwrap();

    let mut rx = tx.subscribe();
    loop {
        let msg = rx.recv().await.unwrap();
        match msg {
            AppMessage::Quit => break,
            _ => continue,
        }
    }
}
