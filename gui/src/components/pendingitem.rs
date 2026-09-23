use common::workspace::manytomany::pendingfile::PendingFile;
use dioxus::prelude::*;

use crate::views::workspace::Message;

#[component]
pub fn PendingItem(
    send_workspace_msg: Action<(Message,), ()>,
    pending_item: ReadSignal<PendingFile>
) -> Element {    
    rsx! {
        div { class: "flex flex-row gap-2",
            input {
                r#type: "checkbox", 
                oninput: move |_| { send_workspace_msg.call(Message::UpdatePendingFileSelection { pending_file: pending_item, new_selection: !(&*pending_item.read()).selected }) }, 
                onclick: move |e| { e.stop_propagation() }, 
                class: "checkbox checkbox-sm",
                checked: (&*pending_item.read()).selected,
            },
            { (&*pending_item.read()).file_path.to_string() }
        }
    }
}