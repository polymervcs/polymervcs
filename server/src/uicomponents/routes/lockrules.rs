use dioxus::prelude::*;

#[component]
pub fn LockRules() -> Element {
    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 max-w-3xl mx-auto p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "Lock Rules"
                }
            }
        }
    }
}
