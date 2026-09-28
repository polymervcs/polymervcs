use std::collections::HashMap;

use common::{client::{CommitDisplayData, FindCommitsAndDisplayData}, db::{branch::Branch, commit::{Commit, CommitId}, user::UserId}};
use dioxus::{fullstack::Loader, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::views::workspace::Message;

#[component]
pub fn Commits(
    send_workspace_msg: Action<(Message,), ()>,
    parent_commit: ReadSignal<Option<Commit>>,
    find_commits_and_display_data: ReadSignal<FindCommitsAndDisplayData>,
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
                        for commit_display_data in find_commits_and_display_data.read().commits.iter().cloned() {
                            {
                                let creator_email = user_emails_by_id.read().get(&commit_display_data.commit.user_id).cloned();
                                let branch_full_name = find_commits_and_display_data.read().branch_full_names
                                    .get(&commit_display_data.branch.branch_id)
                                    .cloned()
                                    .unwrap_or_else(|| commit_display_data.branch.name.clone());
                                rsx! {
                                    commit_row {
                                        send_workspace_msg,
                                        parent_commit_id,
                                        commit_display_data,
                                        branch_full_name,
                                        creator_email,
                                    }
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
    send_workspace_msg: Action<(Message,), ()>,
    parent_commit_id: Option<CommitId>,
    commit_display_data: CommitDisplayData,
    branch_full_name: String,
    creator_email: Option<String>,
) -> Element {
    let commit = commit_display_data.commit;
    let branch = commit_display_data.branch;
    let tr_text_class = if let Some(parent_commit_id) = parent_commit_id && parent_commit_id == commit.commit_id {
        "font-bold".to_string()
    } else {
        String::new()
    };

    rsx! {
        tr { class: tr_text_class,
            td { class: "min-w-12 p-1",
                commit_context_menu {
                    send_workspace_msg,
                    commit: commit.clone(),
                    branch: branch.clone(),
                    cell_value: commit.commit_id.0.to_string(),
                }
            },
            td { class: "min-w-36 p-1",
                commit_context_menu {
                    send_workspace_msg,
                    commit: commit.clone(),
                    branch: branch.clone(),
                    cell_value: creator_email.clone().unwrap_or_else(|| commit.user_id.to_string()),
                }
            },
            td { class: "min-w-84 p-1",
                commit_context_menu {
                    send_workspace_msg,
                    commit: commit.clone(),
                    branch: branch.clone(),
                    cell_value: commit.message.clone(),
                }
            },
            td { class: "min-w-36 p-1",
                commit_context_menu {
                    send_workspace_msg,
                    commit: commit.clone(),
                    branch: branch.clone(),
                    cell_value: branch_full_name,
                }
            },
            td { class: "min-w-48 p-1",
                commit_context_menu {
                    send_workspace_msg,
                    commit: commit.clone(),
                    branch: branch.clone(),
                    cell_value: commit.creation_time.to_string(),
                }
            },
        },
    }
}

#[component]
fn commit_context_menu(
    send_workspace_msg: Action<(Message,), ()>,
    commit: ReadSignal<Commit>,
    branch: ReadSignal<Branch>,
    cell_value: ReadSignal<String>,
) -> Element {
    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                div { class: "p-0.5", {cell_value} }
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
                }
            }
        }
    }
}
