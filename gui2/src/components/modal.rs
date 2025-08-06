use dioxus::prelude::*;

#[derive(PartialEq, Clone, Props)]
pub struct ModalProps {
    pub on_show_modal: EventHandler<Event<FormData>>,
    pub show_modal: Signal<bool>,
    pub header: Element,
    pub children: Element,
}

pub fn modal(props: ModalProps) -> Element {
    rsx! {
        input { oninput: move |e: Event<FormData>| props.on_show_modal.call(e), class: "modal-toggle", id: "add_server_modal", r#type: "checkbox", checked: props.show_modal.into_value() }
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