use std::collections::HashMap;

use common::{client::{BranchDisplayData, BranchDisplayDataStoreExt}, db::{branch::{Branch, BranchId}, user::UserId}};
use dioxus::{fullstack::Loader, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::{resizablecolumn::{ResizableHeader, ResizableTable, use_column_widths}, select::{Select, Selection, use_select_attributes, use_selection}}, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn Branches(
    send_workspace_msg: SendWorkspaceMsg,
    parent_branch: ReadSignal<Branch>,
    branches_display_data: ReadStore<Vec<BranchDisplayData>>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    let branch_ids = use_memo(move || branches_display_data.read().iter().map(|bdd| bdd.branch.branch_id).collect::<Vec<_>>());
    let selection = use_selection();
    let columns = use_column_widths("branches", || vec![192.0, 224.0, 240.0, 64.0]);

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                ResizableTable { columns, class: "table table-pin-rows",
                    thead {
                        tr { class: "bg-base-200 text-sm",
                            ResizableHeader { columns, index: 0, class: "text-left p-1", "Branch" }
                            ResizableHeader { columns, index: 1, class: "text-left p-1", "User" }
                            ResizableHeader { columns, index: 2, class: "text-left p-1", "Creation Date" }
                            ResizableHeader { columns, index: 3, class: "text-left p-1", "ID" }
                            th { class: "p-1" }
                        }
                    }
                    tbody {
                        Select::<BranchId> { keys: branch_ids, selection,
                            for branch_display_data in branches_display_data.iter() {
                                branch_row {
                                    send_workspace_msg,
                                    parent_branch,
                                    branch: branch_display_data.branch(),
                                    user_emails_by_id,
                                    keys: branch_ids,
                                    selection,
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn branch_row(
    send_workspace_msg: SendWorkspaceMsg,
    parent_branch: ReadSignal<Branch>,
    branch: ReadSignal<Branch>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
    keys: ReadSignal<Vec<BranchId>>,
    selection: Signal<Selection<BranchId>>,
) -> Element {
    let user_id = (&*branch.read()).user_id;
    let tr_text_class = if (&*parent_branch.read()).branch_id == (&*branch.read()).branch_id {
        "font-bold"
    } else {
        ""
    };
    let select_attributes = use_select_attributes((&*branch.read()).branch_id, keys, selection);

    rsx! {
        tr { class: "{tr_text_class} aria-selected:bg-primary/25", ..select_attributes,
            td { class: "truncate p-0",
                branch_context_menu { send_workspace_msg, branch,
                    "{(&*branch.read()).name}"
                }
            }
            td { class: "truncate p-0",
                branch_context_menu { send_workspace_msg, branch,
                    if let Some(creator_email) = user_emails_by_id.read().get(&user_id) {
                        "{creator_email}"
                    } else if user_id != UserId::default() {
                        "{user_id}"
                    }
                }
            }
            td { class: "truncate p-0",
                branch_context_menu { send_workspace_msg, branch,
                    "{(&*branch.read()).creation_time}"
                }
            }
            td { class: "truncate p-0",
                branch_context_menu { send_workspace_msg, branch,
                    "{(&*branch.read()).branch_id}"
                }
            }
            td { class: "p-0" }
        }
    }
}

#[component]
fn branch_context_menu(
    send_workspace_msg: SendWorkspaceMsg,
    branch: ReadSignal<Branch>,
    children: Element,
) -> Element {
    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                div { class: "truncate p-0.5",
                    { children }
                }
            }
            // The menu sits inside the row, so clicking an item would also click the row and change the selection
            div { onclick: move |e| e.stop_propagation(),
                ContextMenuContent {
                    class: "py-1 bg-base-200 rounded-sm border-1 font-normal text-xs",
                    ContextMenuItem {
                        class: "px-4 py-1 hover:bg-primary",
                        index: 0usize,
                        value: "".to_string(),
                        on_select: move |_| send_workspace_msg.call(Message::SwitchToBranch { branch }),
                        "Switch to branch"
                    }
                    ContextMenuItem {
                        class: "px-4 py-1 hover:bg-primary",
                        index: 1usize,
                        value: "".to_string(),
                        on_select: move |_| send_workspace_msg.call(Message::RenameBranch { branch }),
                        "Rename Branch"
                    }
                    ContextMenuItem {
                        class: "px-4 py-1 hover:bg-primary",
                        index: 2usize,
                        value: "".to_string(),
                        on_select: move |_| send_workspace_msg.call(Message::DeleteBranch { branch }),
                        "Delete Branch"
                    }
                }
            }
        }
    }
}
