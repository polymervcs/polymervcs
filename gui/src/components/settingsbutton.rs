use commonui::components::icons::settingscog::SettingsCog;
use dioxus::prelude::*;

use crate::components::modals::settingsmodal::SettingsModal;

#[component]
pub fn SettingsButton(class: Option<String>) -> Element {
    let mut is_open = use_signal(|| false);

    rsx! {
        button {
            class: format!("btn btn-ghost btn-square {}", class.unwrap_or_default()),
            r#type: "button",
            title: "Settings",
            aria_label: "Settings",
            aria_haspopup: "dialog",
            onclick: move |_| is_open.set(true),
            SettingsCog {
                class: "h-[1.25em]",
            }
        }
        if is_open() {
            SettingsModal {
                onclose: move || is_open.set(false),
            }
        }
    }
}
