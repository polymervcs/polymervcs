use std::{collections::HashMap, path::PathBuf};

use common::{client::{CommitDisplayData, FindCommitsAndDisplayData, findcommits::find_commits_and_display_data, findusers::find_users}, db::{branch::Branch, commit::{Commit, CommitId}, user::UserId}};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{hooks::useworkspaceresource::WorkspaceResource, views::workspace::Message};

#[component]
pub fn commits(
    send_workspace_msg: Action<(Message,), ()>,
    workspace_resource: WorkspaceResource,
    workspace_dir: ReadStore<PathBuf>,
    parent_commit: Option<Commit>,
) -> Element {
    let commits_display_data_resource = use_resource(move || {
        async move {
            let commits_display_data = match find_commits_and_display_data(&*workspace_dir.read()).await {
                Ok(c) => c,
                Err(err) => {
                    debug!("Error getting commits display data: {:?}", err);
                    FindCommitsAndDisplayData::default()
                }
            };

            commits_display_data
        }
    });

    let find_commits_and_display_data = commits_display_data_resource.suspend()?.cloned();
    let parent_commit_id = parent_commit.and_then(|p| Some(p.commit_id));

    let user_emails_by_id = use_resource(move || {
        async move {
            match find_users(&*workspace_dir.read()).await {
                Ok(users) => users.into_iter().map(|user| (user.id, user.email)).collect(),
                Err(err) => {
                    debug!("Error getting users for creator emails: {:?}", err);
                    HashMap::<UserId, String>::new()
                }
            }
        }
    });
    let user_emails_by_id = user_emails_by_id.suspend()?.cloned();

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
                        for commit_display_data in find_commits_and_display_data.commits {
                            {
                                let creator_email = user_emails_by_id.get(&commit_display_data.commit.user_id).cloned();
                                rsx! {
                                    commit_row {
                                        send_workspace_msg,
                                        workspace_dir,
                                        workspace_resource,
                                        parent_commit_id,
                                        commit_display_data,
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
    workspace_dir: ReadStore<PathBuf>,
    workspace_resource: WorkspaceResource,
    parent_commit_id: Option<CommitId>,
    commit_display_data: CommitDisplayData,
    creator_email: Option<String>,
) -> Element {
    let message = use_signal(|| commit_display_data.commit.message.clone());
    let tr_text_class = if let Some(parent_commit_id) = parent_commit_id && parent_commit_id == commit_display_data.commit.commit_id {
        "font-bold".to_string()
    } else {
        String::new()
    };

    rsx! {
        tr { class: tr_text_class,
            td { class: "min-w-12 p-1",
                commit_context_menu {
                    send_workspace_msg,
                    cell_value: (&commit_display_data.commit.commit_id.0).to_string(),
                    commit: commit_display_data.commit,
                    branch: commit_display_data.branch,
                }
            },
            // td { class: "min-w-36 p-1",
            //     commit_context_menu {
            //         send_workspace_msg,
            //         commit_id,
            //         message,
            //         cell_value: creator_email.clone().unwrap_or_else(|| commit_display_data.user_id.to_string()),
            //     }
            // },
            // td { class: "min-w-84 p-1",
            //     commit_context_menu {
            //         send_workspace_msg,
            //         commit_id,
            //         message,
            //         cell_value: commit_display_data.message,
            //     }
            // },
            // td { class: "min-w-36 p-1",
            //     commit_context_menu {
            //         send_workspace_msg,
            //         commit_id,
            //         message,
            //         cell_value: commit_display_data.branch_name,
            //     }
            // },
            // td { class: "min-w-48 p-1",
            //     commit_context_menu {
            //         send_workspace_msg,
            //         commit_id,
            //         message: message.clone(),
            //         cell_value: commit_display_data.creation_time.to_string(),
            //     }
            // },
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
