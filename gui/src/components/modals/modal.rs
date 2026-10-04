use dioxus::prelude::*;

use rand::RngExt;
use rand::distr::Alphanumeric;

#[component]
pub fn Modal(onclose: Callback, header: Element, body: Element) -> Element {
    let id: String = rand::rng().sample_iter(Alphanumeric)
        .take(7)
        .map(char::from)
        .collect();

    rsx! {
        input { oninput: move |_| { onclose(()) }, class: "modal-toggle", id: id.clone(), r#type: "checkbox", checked: true }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex w-full items-center justify-between text-2xl",
                    { header }
                    label { class: "btn btn-sm btn-circle btn-neutral", r#for: id, "x" }
                }                
                hr { class: "h-px my-6 border-0 bg-primary" }
                { body }
            }
        }
    }
}