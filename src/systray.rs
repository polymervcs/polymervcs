use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use tray_item::TrayItem;

pub enum Message {
    Quit,
}

pub struct SysTray {
    pub tray: TrayItem,
    pub rx: Receiver<Message>,
}

pub fn new() -> SysTray {
    let mut tray = TrayItem::new("Version Control", "systray").unwrap();
    let (tx, rx) = mpsc::channel();

    tray.add_menu_item("Quit", move || tx.send(Message::Quit).unwrap()).unwrap();
    
    SysTray {
        tray: tray,
        rx: rx
    }
}
