use std::collections::HashMap;

use common::{client::{CommitDisplayDataStoreExt, FindCommitsAndDisplayData, FindCommitsAndDisplayDataStoreExt}, db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, user::UserId}};
use dioxus::{fullstack::Loader, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::{resizablecolumn::{ResizableHeader, ResizableTable, use_column_widths}, select::{Select, Selection, use_select_attributes, use_selection}}, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn Commits(
    send_workspace_msg: SendWorkspaceMsg,
    parent_commit: ReadSignal<Option<Commit>>,
    find_commits_and_display_data: ReadStore<FindCommitsAndDisplayData>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    let parent_commit_id = (&*parent_commit.read()).as_ref().and_then(|p| Some(p.commit_id));
    let commit_ids = use_memo(move || find_commits_and_display_data.commits().read().iter().map(|cdd| cdd.commit.commit_id).collect::<Vec<_>>());
    let deletable_commit_ids = use_memo(move || find_commits_and_display_data.read().deletable_commit_ids());
    let selection = use_selection();
    // Fits the minimum window width, with room left for a vertical scrollbar
    let columns = use_column_widths("commits", || vec![64.0, 208.0, 320.0, 176.0, 208.0]);

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                ResizableTable { columns, class: "table table-pin-rows",
                    thead {
                        tr { class: "bg-base-200 text-sm",
                            ResizableHeader { columns, index: 0, class: "text-left p-1", "ID" }
                            ResizableHeader { columns, index: 1, class: "text-left p-1", "User" }
                            ResizableHeader { columns, index: 2, class: "text-left p-1", "Message" }
                            ResizableHeader { columns, index: 3, class: "text-left p-1", "Branch" }
                            ResizableHeader { columns, index: 4, class: "text-left p-1", "Creation Date" }
                            th { class: "p-1" }
                        }
                    }
                    tbody { class: "text-xs",
                        Select::<CommitId> { keys: commit_ids, selection,
                            for commit_display_data in find_commits_and_display_data.commits().iter() {
                                commit_row {
                                    send_workspace_msg,
                                    parent_commit_id,
                                    can_delete: deletable_commit_ids.read().contains(&commit_display_data.commit().read().commit_id),
                                    commit: commit_display_data.commit(),
                                    branch: commit_display_data.branch(),
                                    branch_full_names: find_commits_and_display_data.branch_full_names(),
                                    user_emails_by_id,
                                    keys: commit_ids,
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
fn commit_row(
    send_workspace_msg: SendWorkspaceMsg,
    parent_commit_id: Option<CommitId>,
    can_delete: bool,
    commit: ReadSignal<Commit>,
    branch: ReadSignal<Branch>,
    branch_full_names: ReadSignal<HashMap<BranchId, String>>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
    keys: ReadSignal<Vec<CommitId>>,
    selection: Signal<Selection<CommitId>>,
) -> Element {
    let commit_id = (&*commit.read()).commit_id;
    let user_id = (&*commit.read()).user_id;
    let branch_id = (&*branch.read()).branch_id;
    let is_working_parent = parent_commit_id == Some(commit_id);
    let tr_text_class = if is_working_parent {
        "font-bold"
    } else {
        ""
    };
    let select_attributes = use_select_attributes(commit_id, keys, selection);

    rsx! {
        tr { class: "{tr_text_class} aria-selected:bg-primary/25", ..select_attributes,
            td { class: "truncate p-1",
                commit_context_menu { send_workspace_msg, commit, branch, is_working_parent, can_delete,
                    "{commit_id.0}"
                }
            },
            td { class: "truncate p-1",
                commit_context_menu { send_workspace_msg, commit, branch, is_working_parent, can_delete,
                    if let Some(creator_email) = user_emails_by_id.read().get(&user_id) {
                        "{creator_email}"
                    } else {
                        "{user_id}"
                    }
                }
            },
            td { class: "truncate p-1",
                commit_context_menu { send_workspace_msg, commit, branch, is_working_parent, can_delete,
                    "{(&*commit.read()).message}"
                }
            },
            td { class: "truncate p-1",
                commit_context_menu { send_workspace_msg, commit, branch, is_working_parent, can_delete,
                    if let Some(branch_full_name) = branch_full_names.read().get(&branch_id) {
                        "{branch_full_name}"
                    } else {
                        "{(&*branch.read()).name}"
                    }
                }
            },
            td { class: "truncate p-1",
                commit_context_menu { send_workspace_msg, commit, branch, is_working_parent, can_delete,
                    "{(&*commit.read()).creation_time}"
                }
            },
            td { class: "p-1" },
        },
    }
}

#[component]
fn commit_context_menu(
    send_workspace_msg: SendWorkspaceMsg,
    commit: ReadSignal<Commit>,
    branch: ReadSignal<Branch>,
    is_working_parent: bool,
    can_delete: bool,
    children: Element,
) -> Element {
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

    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                div { class: "truncate p-0.5", {children} }
            }
            // The menu sits inside the row, so clicking an item would also click the row and change the selection
            div { onclick: move |e| e.stop_propagation(),
                ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal",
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
        }
    }
}
