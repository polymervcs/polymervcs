use dioxus::prelude::*;

#[component]
pub fn branch_name(name: String) -> Element {
    rsx! {
        div {
            class: "absolute top-4 left-0 p-1 text-xs text-nowrap bg-info text-info-content rounded-sm",
            z_index: "10",
            { name }
        }
    }
}
