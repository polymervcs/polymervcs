use common::workspace::manytomany::pendingfile::PendingFile;
use dioxus::prelude::*;

use crate::{components::select::{Selection, use_select_attributes}, views::workspace::Message};

#[component]
pub fn PendingItem(
    send_workspace_msg: Action<(Message,), ()>,
    pending_item: ReadSignal<PendingFile>,
    keys: ReadSignal<Vec<String>>,
    selection: Signal<Selection<String>>,
) -> Element {
    // The row itself is rendered here rather than by the group, so it can be made selectable
    let select_attributes = use_select_attributes((&*pending_item.read()).path.clone(), keys, selection);

    rsx! {
        li { class: "list-row py-0.5 pl-13 aria-selected:bg-primary/25 aria-selected:rounded-none", ..select_attributes,
            div { class: "flex flex-row gap-2",
                input {
                    r#type: "checkbox",
                    // Don't let the browser toggle the box; `checked` follows the store once the update is saved,
                    // so a failed update can't leave the box out of sync.
                    // Stopping propagation also keeps the click from changing the row selection.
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
}
