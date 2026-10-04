use dioxus::{CapturedError, prelude::*};
use rand::{RngExt, distr::Alphanumeric};

#[component]
pub fn OperationModal(
    operation: String
) -> Element {
    let id: String = rand::rng().sample_iter(Alphanumeric)
        .take(7)
        .map(char::from)
        .collect();

    rsx! {
        input { class: "modal-toggle", id: id.clone(), r#type: "checkbox", checked: true }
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
    let id: String = rand::rng().sample_iter(Alphanumeric)
        .take(7)
        .map(char::from)
        .collect();

    rsx! {
        input { oninput: move |_| { onclose(()) }, class: "modal-toggle", id: id.clone(), r#type: "checkbox", checked: true }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex flex-row w-full",
                    div { class: "grow text-2xl",
                        { operation }
                    },
                    label { class: "btn btn-sm btn-circle btn-neutral", r#for: id.clone(), "x" }
                }
                hr { class: "h-px my-6 border-0 bg-error" }
                div { class: "text-sm",
                    { err.to_string() }
                }
            }
        }
    }
}
