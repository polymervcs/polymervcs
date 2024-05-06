use crate::appmessage::AppMessage;

use tokio::sync::broadcast::{Sender};
use tray_item::TrayItem;

pub async fn init(tx: Sender<AppMessage>) {    
    let mut tray = TrayItem::new("Version Control", "systray").unwrap();

    let inner_tx = tx.clone();
    tray.add_menu_item(
        "Quit", move || { inner_tx.send(AppMessage::Quit).unwrap(); }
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
