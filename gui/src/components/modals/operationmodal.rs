use dioxus::{CapturedError, prelude::*};

#[component]
pub fn OperationModal(
    operation: String
) -> Element {
    rsx! {
        input { class: "modal-toggle", r#type: "checkbox", checked: true, tabindex: "-1", aria_hidden: "true" }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex flex-row f-full m-auto gap-2",
                    { operation },
                    span { class: "loading loading-xs loading-spinner text-primary" },
                },
            }
        }
    }
}

#[component]
pub fn OperationErrorModal(
    operation: ReadSignal<String>,
    err: CapturedError,
    onclose: Callback
) -> Element {
    rsx! {
        input { class: "modal-toggle", r#type: "checkbox", checked: true, tabindex: "-1", aria_hidden: "true" }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex flex-row w-full",
                    div { class: "grow text-2xl",
                        { operation }
                    },
                    button {
                        class: "btn btn-sm btn-circle btn-neutral",
                        r#type: "button",
                        title: "Close",
                        aria_label: "Close",
                        onclick: move |_| onclose(()),
                        "x"
                    }
                }
                hr { class: "h-px my-6 border-0 bg-error" }
                div { class: "text-sm",
                    { err.to_string() }
                }
            }
        }
    }
}
