use common::workspace::manytomany::pendingfile::PendingFile;
use dioxus::prelude::*;

#[component]
pub fn pending_item(pending_item: PendingFile) -> Element {
    let on_select_one = move |e:Event<MouseData>| {
        e.stop_propagation();
    };
    
    rsx! {
        div { class: "flex flex-row gap-2",
            input { r#type: "checkbox", onclick: on_select_one, class: "checkbox checkbox-sm" },
            { "file 1" }
        }
    }
}