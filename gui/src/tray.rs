use dioxus::desktop::muda::MenuItem;
use dioxus::desktop::trayicon::{init_tray_icon, DioxusTrayMenu};
use dioxus::desktop::{use_tray_icon_event_handler, use_tray_menu_event_handler};
use dioxus::logger::tracing;

const EXIT_ID: &str = "EXIT"; 

pub(crate) fn init_tray() {    
    let menu = DioxusTrayMenu::new();
    menu.append(&MenuItem::with_id (EXIT_ID, "Exit", true, None)).unwrap();
    init_tray_icon(menu, None);

    use_tray_icon_event_handler(move |event| {
        match event.id().0.as_str() {
            EXIT_ID => {
                tracing::debug!("MenuEvent: Exit");
            }
            _ => { }
        }
    });

    use_tray_menu_event_handler(move |event| {
        match event.id().0.as_str() {
            EXIT_ID => {
                // tray menu event handling is broken for the moment
                // https://github.com/DioxusLabs/dioxus/issues/4495
                tracing::debug!("MenuEvent: Exit");
            }
            _ => { }
        }
    });
}