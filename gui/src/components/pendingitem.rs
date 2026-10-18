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
                // Don't let the browser toggle the box; `checked` follows the store once the update is saved,
                // so a failed update can't leave the box out of sync.
                onclick: move |e| {
                    e.stop_propagation();
                    e.prevent_default();
                    send_workspace_msg.call(Message::UpdatePendingFileToBeCommitted { pending_file: pending_item, to_be_committed: !(&*pending_item.read()).to_be_committed });
                },
                class: "checkbox checkbox-sm",
                checked: (&*pending_item.read()).to_be_committed,
            },
            { (&*pending_item.read()).path.to_string() }
        }
    }
}