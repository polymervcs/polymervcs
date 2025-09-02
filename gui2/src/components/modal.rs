use dioxus::prelude::*;

#[derive(PartialEq, Clone, Props)]
pub struct ModalProps {
    pub show_modal: Signal<bool>,
    pub header: Element,
    pub children: Element,
}

pub fn modal(mut props: ModalProps) -> Element {
    let show_modal = *props.show_modal.read();

    rsx! {
        input { oninput: move |_| {let old = show_modal; props.show_modal.set(!old) }, class: "modal-toggle", id: "add_server_modal", r#type: "checkbox", checked: show_modal.to_string() }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full",
                div { class: "flex w-full items-center justify-between",
                    { props.header }
                    label { class: "btn btn-sm btn-circle", r#for: "add_server_modal", "x" }
                }                
                hr { class: "h-px my-6 border-0 bg-accent" }
                div { class: "flex w-full gap-1",
                    { props.children }
                }                    
            }
        }
    }
}