use common::db::{branch::Branch, commit::{Commit, CommitId}};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::{branchexplorer::{branchname, AnchorMountedDataMap, ArrowAnchor}, icons, select::{Selection, use_select_attributes}}, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn commit(
    send_workspace_msg: SendWorkspaceMsg,
    commit: ReadSignal<Commit>,
    branch: ReadSignal<Branch>,
    branch_name: String,
    show_as_first: bool,
    show_as_last: bool,
    anchor_mounted_data: Signal<AnchorMountedDataMap>,
    bg_class: String,
    grid_column_start: usize,
    grid_row_start: usize,
    is_working_parent: bool,
    has_pending_changes: bool,
    can_delete: bool,
    keys: ReadSignal<Vec<CommitId>>,
    selection: Signal<Selection<CommitId>>,
) -> Element {
    
    let border_left = if show_as_first { "border-l-1 rounded-l-sm" } else { "" };
    let border_right = if show_as_last { "border-r-1 rounded-r-sm" } else { "" };
    let merge_from_this_commit_class = if is_working_parent {
        "px-4 py-1 opacity-50 cursor-not-allowed"
    } else {
        "px-4 py-1 hover:bg-primary"
    };
    let delete_commit_class = if can_delete {
        "px-4 py-1 hover:bg-primary"
    } else {
        "px-4 py-1 opacity-50 cursor-not-allowed"
    };
    // Pending work moves the home badge onto the working commit that follows this one
    let show_home = is_working_parent && !has_pending_changes;

    let commit_id = commit.read().commit_id;
    let onmounted = move |e: Event<MountedData>| {
        anchor_mounted_data.write().insert(ArrowAnchor::Commit(commit_id), e.data());
    };
    let select_attributes = use_select_attributes(commit_id, keys, selection);

    rsx! {
        div { class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(grid_column_start),
            grid_row_start: Some(grid_row_start),
            if show_as_first {
                branchname::branch_name { name: branch_name }
            }
            div { class: format!("bg-neutral h-1/4 w-full border-y-1 border-primary {border_left} {border_right}") },
            div { class: "absolute flex justify-center items-center",
                onmounted,
                ContextMenu { class: "flex",
                    ContextMenuTrigger { class: "flex",
                        div { class: "badge badge-xl bg-primary border-none aria-selected:outline-2 aria-selected:outline-offset-2 aria-selected:outline-primary", ..select_attributes,
                            if show_home {
                                icons::home::home { class: "absolute text-primary-content" }
                            }
                        },
                    }
                    ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal text-xs", z_index: "10",
                        ContextMenuItem {
                            class: "px-4 py-1 hover:bg-primary",
                            index: 0usize,
                            value: "".to_string(),
                            on_select: move |_| send_workspace_msg.call(Message::SwitchToCommit { commit }),
                            "Switch to commit"
                        },
                        ContextMenuItem {
                            class: "px-4 py-1 hover:bg-primary",
                            index: 1usize,
                            value: "".to_string(),
                            on_select: move |_| send_workspace_msg.call(Message::EditCommitMessage { commit }),
                            "Change Message"
                        },
                        ContextMenuItem {
                            class: "px-4 py-1 hover:bg-primary",
                            index: 2usize,
                            value: "".to_string(),
                            on_select: move |_| send_workspace_msg.call(Message::CreateBranchFromCommit { commit, branch }),
                            "Create branch from this commit"
                        },
                        ContextMenuItem {
                            class: merge_from_this_commit_class,
                            index: 3usize,
                            value: "".to_string(),
                            disabled: is_working_parent,
                            on_select: move |_| send_workspace_msg.call(Message::MergeFromCommit { commit }),
                            "Merge from this commit"
                        },
                        ContextMenuItem {
                            class: delete_commit_class,
                            index: 4usize,
                            value: "".to_string(),
                            disabled: !can_delete,
                            on_select: move |_| send_workspace_msg.call(Message::DeleteCommit { commit }),
                            "Delete commit"
                        }
                    }
                }
            },
        }
    }
}