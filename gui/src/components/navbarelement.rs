use dioxus::prelude::*;

#[component]
pub fn NavbarElement(children: Element) -> Element {    
    rsx! {
        div {
            class: "flex text-sm opacity-70 items-center justify-center",
            { children }
        },
    }
}