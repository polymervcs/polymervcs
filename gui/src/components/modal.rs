use dioxus::prelude::*;

use rand::Rng;
use rand::distr::Alphanumeric;

#[component]
pub fn modal(mut show_modal: Signal<bool>, header: Element, body: Element) -> Element {
    let id: String = rand::rng().sample_iter(Alphanumeric)
        .take(7)
        .map(char::from)
        .collect();

    rsx! {
        input { oninput: move |_| {let old = *show_modal.read(); show_modal.set(!old) }, class: "modal-toggle", id: id.clone(), r#type: "checkbox", checked: show_modal.to_string() }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full",
                div { class: "flex w-full items-center justify-between",
                    { header }
                    label { class: "btn btn-sm btn-circle btn-neutral", r#for: id, "x" }
                }                
                hr { class: "h-px my-6 border-0 bg-accent" }
                { body }
            }
        }
    }
}