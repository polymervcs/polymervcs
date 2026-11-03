use dioxus::prelude::*;

#[component]
pub fn DetailsPanel(
    is_open: bool,
    children: Element,
) -> Element {
    rsx! {
        // The outer width animates while the inner width stays fixed, so the contents slide rather than reflow
        div {
            class: format!("ml-auto shrink-0 overflow-hidden transition-[width] duration-200 {}", if is_open { "w-120" } else { "w-0" }),
            aria_hidden: "{!is_open}",
            div { class: "w-120 h-full pl-2",
                div { class: "h-full p-2 bg-base-200 rounded-lg overflow-y-auto",
                    h2 { class: "font-bold mb-2", "Details" }
                    {children}
                }
            }
        }
    }
}
