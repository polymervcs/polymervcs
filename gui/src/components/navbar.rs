use dioxus::prelude::*;

use crate::components::settingsbutton::SettingsButton;

#[component]
pub fn Navbar(children: Element) -> Element {    
    rsx! {
        div {
            class: "bg-neutral flex flex-row-reverse gap-2",
            SettingsButton {
                class: "bg-neutral",
            }
            { children }
        },
    }
}