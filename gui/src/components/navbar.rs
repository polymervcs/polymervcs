use dioxus::prelude::*;

#[component]
pub fn Navbar(children: Element) -> Element {    
    rsx! {
        div {
            class: "bg-neutral flex flex-row-reverse gap-2",
            { children }
        },
    }
}