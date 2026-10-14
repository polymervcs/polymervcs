use dioxus::prelude::*;

#[component]
pub fn Modal(onclose: Callback, header: Element, body: Element) -> Element {
    rsx! {
        input { class: "modal-toggle", r#type: "checkbox", checked: true, tabindex: "-1", aria_hidden: "true" }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex w-full items-center justify-between text-2xl",
                    { header }
                    button {
                        class: "btn btn-sm btn-circle btn-neutral",
                        r#type: "button",
                        title: "Close",
                        aria_label: "Close",
                        onclick: move |_| onclose(()),
                        "x"
                    }
                }
                hr { class: "h-px my-6 border-0 bg-primary" }
                { body }
            }
        }
    }
}