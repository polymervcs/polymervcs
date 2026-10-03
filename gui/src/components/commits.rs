use std::collections::HashMap;

use common::{client::{CommitDisplayDataStoreExt, FindCommitsAndDisplayData, FindCommitsAndDisplayDataStoreExt}, db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, user::UserId}};
use dioxus::{fullstack::Loader, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::views::workspace::{Message, SendWorkspaceMsg};

#[component]
pub fn Commits(
    send_workspace_msg: SendWorkspaceMsg,
    parent_commit: ReadSignal<Option<Commit>>,
    find_commits_and_display_data: ReadStore<FindCommitsAndDisplayData>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    let parent_commit_id = (&*parent_commit.read()).as_ref().and_then(|p| Some(p.commit_id));

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                table { class: "table table-auto table-pin-rows",
                    thead {
                        tr { class: "bg-base-200 text-sm",
                            th { class: "min-w-12 text-left p-1", "ID" }
                            td { class: "min-w-36 text-left p-1", "User" }
                            th { class: "min-w-84 text-left p-1", "Message" }
                            td { class: "min-w-36 text-left p-1", "Branch" }
                            td { class: "min-w-48 text-left p-1", "Creation Date" }
                        }
                    }
                    tbody { class: "text-xs",
                        for commit_display_data in find_commits_and_display_data.commits().iter() {
                            commit_row {
                                send_workspace_msg,
                                parent_commit_id,
                                commit: commit_display_data.commit(),
                                branch: commit_display_data.branch(),
                                branch_full_names: find_commits_and_display_data.branch_full_names(),
                                user_emails_by_id,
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
    commit: ReadSignal<Commit>,
    branch: ReadSignal<Branch>,
    branch_full_names: ReadSignal<HashMap<BranchId, String>>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    let commit_id = (&*commit.read()).commit_id;
    let user_id = (&*commit.read()).user_id;
    let branch_id = (&*branch.read()).branch_id;
    let tr_text_class = if parent_commit_id == Some(commit_id) {
        "font-bold"
    } else {
        ""
    };

    rsx! {
        tr { class: tr_text_class,
            td { class: "min-w-12 p-1",
                commit_context_menu { send_workspace_msg, commit, branch,
                    "{commit_id.0}"
                }
            },
            td { class: "min-w-36 p-1",
                commit_context_menu { send_workspace_msg, commit, branch,
                    if let Some(creator_email) = user_emails_by_id.read().get(&user_id) {
                        "{creator_email}"
                    } else {
                        "{user_id}"
                    }
                }
            },
            td { class: "min-w-84 p-1",
                commit_context_menu { send_workspace_msg, commit, branch,
                    "{(&*commit.read()).message}"
                }
            },
            td { class: "min-w-36 p-1",
                commit_context_menu { send_workspace_msg, commit, branch,
                    if let Some(branch_full_name) = branch_full_names.read().get(&branch_id) {
                        "{branch_full_name}"
                    } else {
                        "{(&*branch.read()).name}"
                    }
                }
            },
            td { class: "min-w-48 p-1",
                commit_context_menu { send_workspace_msg, commit, branch,
                    "{(&*commit.read()).creation_time}"
                }
            },
        },
    }
}

#[component]
fn commit_context_menu(
    send_workspace_msg: SendWorkspaceMsg,
    commit: ReadSignal<Commit>,
    branch: ReadSignal<Branch>,
    children: Element,
) -> Element {
    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                div { class: "p-0.5", {children} }
            }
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
                    class: "px-4 py-1 hover:bg-primary",
                    index: 3usize,
                    value: "".to_string(),
                    on_select: move |_| send_workspace_msg.call(Message::MergeFromCommit { commit }),
                    "Merge from this commit"
                }
            }
        }
    }
}
