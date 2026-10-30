use common::{client::diff::DiffBase, workspace::manytomany::pendingfile::PendingFile};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::select::{Selection, use_select_attributes}, views::workspace::Message};

#[component]
pub fn PendingItem(
    send_workspace_msg: Action<(Message,), ()>,
    pending_item: ReadSignal<PendingFile>,
    keys: ReadSignal<Vec<String>>,
    selection: Signal<Selection<String>>,
    selected_merged_paths: ReadSignal<Vec<String>>,
) -> Element {
    // The row itself is rendered here rather than by the group, so it can be made selectable
    let select_attributes = use_select_attributes((&*pending_item.read()).path.clone(), keys, selection);

    let selected_count = selection.read().selected_count();
    let diff_label = if selected_count > 1 { format!("Diff {selected_count} items to workspace") } else { "Diff to workspace".to_string() };
    // Folders in a bigger selection are skipped when diffing
    let can_diff = selected_count > 1 || !(&*pending_item.read()).is_dir;
    let diff_class = if can_diff {
        "px-4 py-1 hover:bg-primary"
    } else {
        "px-4 py-1 opacity-50 cursor-not-allowed"
    };
    let merged_count = selected_merged_paths.read().len();
    let merge_resolution_label = if merged_count > 1 { format!("Diff {merged_count} items to merge resolution") } else { "Diff to merge resolution".to_string() };

    rsx! {
        li { class: "list-row py-0.5 pl-13 aria-selected:bg-primary/25 aria-selected:rounded-none", ..select_attributes,
            div { class: "col-span-full",
                ContextMenu {
                    ContextMenuTrigger {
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
                    // The menu sits inside the row, so clicking an item would also click the row and change the selection
                    div { onclick: move |e| e.stop_propagation(),
                        ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal",
                            ContextMenuItem {
                                class: diff_class,
                                index: 0usize,
                                value: "".to_string(),
                                disabled: !can_diff,
                                on_select: move |_| send_workspace_msg.call(Message::DiffInExternalTool { paths: selection.read().selected_in_order(&keys.read()), base: DiffBase::Committed }),
                                { diff_label }
                            },
                            if merged_count > 0 {
                                ContextMenuItem {
                                    class: "px-4 py-1 hover:bg-primary",
                                    index: 1usize,
                                    value: "".to_string(),
                                    on_select: move |_| send_workspace_msg.call(Message::DiffInExternalTool { paths: selected_merged_paths.cloned(), base: DiffBase::MergeResolution }),
                                    { merge_resolution_label }
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}
