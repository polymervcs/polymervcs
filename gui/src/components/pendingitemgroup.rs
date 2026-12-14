use std::collections::HashMap;

use common::{client::lock::FileLock, db::user::UserId, paths::RepoPath, workspace::{manytomany::pendingfile::PendingFile, workspace::Workspace}};
use dioxus::{fullstack::Loader, prelude::*};
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};

use crate::{components::{icons, pendingitem::PendingItem, select::Selection}, views::workspace::Message};

#[component]
pub fn pending_item_group(
    send_workspace_msg: Action<(Message,), ()>,
    keys: ReadSignal<Vec<RepoPath>>,
    selection: Signal<Selection<RepoPath>>,
    selected_merged_paths: ReadSignal<Vec<RepoPath>>,
    file_locks: ReadSignal<HashMap<RepoPath, FileLock>>,
    workspace: ReadSignal<Workspace>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
    group_name: String, 
    badge_class: String, 
    badge_letter: String,
    pending_items: ReadStore<Vec<PendingFile>>,
    #[props(default)]
    default_open: bool,
    #[props(default)]
    on_open_change: Callback<bool>,
) -> Element {
    if pending_items.len() <= 0 { return rsx! {} };

    let all_to_be_committed = pending_items.iter().all(|p| p.read().to_be_committed);
    
    rsx! {
        Collapsible {
            default_open,
            on_open_change,
            CollapsibleTrigger {
                div {
                    class: "flex flex-row px-1 gap-2 justify-center items-center",
                    icons::arrowsupdown::arrows_up_down { },
                    input {
                        class: "checkbox checkbox-xs",
                        // See PendingItem: `checked` follows the store rather than the browser's toggle.
                        onclick: move |e| {
                            e.stop_propagation();
                            e.prevent_default();
                            send_workspace_msg.call(Message::UpdatePendingFilesToBeCommitted{ pending_files: pending_items, to_be_committed: !all_to_be_committed });
                        },
                        r#type: "checkbox",
                        checked: all_to_be_committed
                    },
                    div {
                        class: format!("badge badge-xs font-medium {badge_class}"),
                        { badge_letter } 
                    },                  
                    { group_name },
                }
            },
            CollapsibleContent {
                if pending_items.len() > 0usize {
                    ul { class: "list",
                        for pending_item in pending_items.iter() {
                            PendingItem {
                                send_workspace_msg,
                                pending_item,
                                keys,
                                selection,
                                selected_merged_paths,
                                file_locks,
                                workspace,
                                user_emails_by_id,
                            },
                        }
                    }
                }
            }
        }
    }
}
