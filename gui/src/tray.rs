use dioxus::desktop::{muda::MenuItem, trayicon::{init_tray_icon, DioxusTrayMenu}, use_tray_icon_event_handler, use_tray_menu_event_handler};
use dioxus::prelude::*;

const EXIT_ID: &str = "EXIT"; 

pub(crate) fn init_tray() {    
    let menu = DioxusTrayMenu::new();
    #[expect(clippy::unwrap_used, reason = "appending a new item to a new menu doesn't fail")]
    menu.append(&MenuItem::with_id (EXIT_ID, "Exit", true, None)).unwrap();
    init_tray_icon(menu, None);

    use_tray_icon_event_handler(move |event| {
        match event.id().0.as_str() {
            EXIT_ID => {
                debug!("MenuEvent: Exit");
            }
            _ => { }
        }
    });

    use_tray_menu_event_handler(move |event| {
        match event.id().0.as_str() {
            EXIT_ID => {
                // tray menu event handling is broken for the moment
                // https://github.com/DioxusLabs/dioxus/issues/4495
                debug!("MenuEvent: Exit");
            }
            _ => { }
        }
    });
}