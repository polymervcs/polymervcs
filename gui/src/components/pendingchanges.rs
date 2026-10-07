use common::{localconfig::localconfig::*, workspace::manytomany::pendingfile::PendingFile};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{components::{merge::MergeTitleRow, pendingitemgroup::pending_item_group}, views::workspace::{Message, SendWorkspaceMsg}};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Store, Default)]
pub(crate) struct PendingFilesResult {
    pub all_files: Vec<PendingFile>,
    pub added_files: Vec<PendingFile>,
    pub deleted_files: Vec<PendingFile>,
    pub changed_files: Vec<PendingFile>,
    pub renamed_files: Vec<PendingFile>,
}

#[component]
pub fn PendingChanges(
    send_workspace_msg: SendWorkspaceMsg,
    // WriteStore (not ReadStore) so the field projections below can convert into ReadStore<Vec<PendingFile>>;
    // dioxus-stores only implements that conversion for writable lenses.
    pending_changes: WriteStore<PendingFilesResult>,
    workspace_view: Store<WorkspaceViewState>,
    is_merge_ready: bool,
    merge_from_branch_full_name: ReadSignal<Option<String>>,
) -> Element {
    let mut pending_comment = use_signal(|| String::new());

    info!("pending_changes.added_files().len() {:?}", pending_changes.added_files().read().len());

    rsx! {
        div { class: "grid grid-cols-1 gap-2",
            div { class: "grid grid-cols-12 w-full max-w-full gap-1",
                button {
                    class: "btn col-span-2",
                    onclick: move |_| { send_workspace_msg.call(Message::Refresh) },
                    "Refresh"
                },
                button {
                    class: "btn btn-primary col-span-2", 
                    onclick: move |_| { send_workspace_msg.call(Message::Commit { message: pending_comment }) },
                    "Commit"
                },
                button {
                    class: "btn btn-error col-span-2 col-start-11",
                    onclick: move |_|  { send_workspace_msg.call(Message::Undo) },
                    "Undo"
                },
            },
            if is_merge_ready {
                // Undo resets a ready merge, so there's no cancel button here
                MergeTitleRow { send_workspace_msg, from_branch_full_name: merge_from_branch_full_name, show_cancel: false }
            }
            textarea {
                class: "textarea textarea-info w-full border-primary border-2 rounded-lg",
                placeholder: "Comment",
                value: "{pending_comment}",
                oninput: move |e| { pending_comment.set(e.value()) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Changed items".to_string(),
                badge_class: "badge-info".to_string(),
                badge_letter: "C".to_string(),
                pending_items: pending_changes.changed_files(),
                default_open: workspace_view.changed_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.changed_items_expanded().set(open) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Added items".to_string(),
                badge_class: "badge-primary".to_string(),
                badge_letter: "A".to_string(),
                pending_items: pending_changes.added_files(),
                default_open: workspace_view.added_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.added_items_expanded().set(open) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Deleted items".to_string(),
                badge_class: "badge-error".to_string(),
                badge_letter: "D".to_string(),
                pending_items: pending_changes.deleted_files(),
                default_open: workspace_view.deleted_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.deleted_items_expanded().set(open) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Renamed items".to_string(),
                badge_class: "badge-secondary".to_string(),
                badge_letter: "R".to_string(),
                pending_items: pending_changes.renamed_files(),
                default_open: workspace_view.renamed_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.renamed_items_expanded().set(open) },
            }
        }
    }
}
