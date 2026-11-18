use dioxus::desktop::wry;
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

const INSTALLER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

pub fn is_installed() -> bool {
    wry::webview_version().is_ok_and(|version| !version.is_empty())
}

pub fn offer_install() {
    let choice = MessageDialog::new()
        .set_level(MessageLevel::Error)
        .set_title("PolymerVCS")
        .set_description("PolymerVCS needs the Microsoft Edge WebView2 Runtime, which isn't installed on this PC.\n\n\
            Download its installer from Microsoft now? Once it's installed, start PolymerVCS again.")
        .set_buttons(MessageButtons::YesNo)
        .show();
    if choice == MessageDialogResult::Yes && webbrowser::open(INSTALLER_URL).is_err() {
        MessageDialog::new()
            .set_level(MessageLevel::Error)
            .set_title("PolymerVCS")
            .set_description(format!("Couldn't open your web browser. Download the WebView2 Runtime installer from {INSTALLER_URL}"))
            .set_buttons(MessageButtons::Ok)
            .show();
    }
}
