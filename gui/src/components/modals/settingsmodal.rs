use dioxus::prelude::*;

use crate::components::modals::modal::Modal;

#[component]
pub fn SettingsModal(onclose: Callback) -> Element {
    rsx! {
        Modal {
            onclose,
            header: rsx! { "Settings" },
            body: rsx! {},
        }
    }
}
