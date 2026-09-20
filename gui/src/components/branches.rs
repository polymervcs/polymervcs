use std::{collections::HashMap, path::PathBuf};

use common::{client::{BranchDisplayData, branch::rename_branch, findbranches::find_branches_and_display_data, findusers::find_users, switchtocommit::SwitchHasPendingChangesError}, db::{branch::{Branch, BranchId}, user::UserId}};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::modals::{modal, operationmodal::{OperationErrorModal, OperationModal}}, hooks::useworkspaceresource::WorkspaceResource, views::workspace::Message};

#[component]
pub fn branches(
    send_workspace_msg: Action<(Message,), ()>,
    workspace_resource: WorkspaceResource,
    workspace_dir: ReadStore<PathBuf>,
    parent_branch: Branch,
) -> Element {
    let mut rename_name = use_signal(|| String::new());

    let branches_resource_workspace_dir = workspace_dir.clone();
    let mut branches_display_data_resource = use_resource(move || {
        let workspace_dir = branches_resource_workspace_dir.clone();
        async move {
            match find_branches_and_display_data(&*workspace_dir.read()).await {
                Ok(branches_display_data) => branches_display_data,
                Err(err) => {
                    debug!("Error getting branches display data: {:?}", err);
                    vec![]
                }
            }
        }
    });

    let branches_display_data = branches_display_data_resource.suspend()?.cloned();

    let users_resource_workspace_dir = workspace_dir.clone();
    let user_emails_by_id = use_resource(move || {
        let workspace_dir = users_resource_workspace_dir.clone();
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

    let rename_workspace_dir = workspace_dir.clone();
    

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                table { class: "table table-auto table-pin-rows",
                    thead {
                        tr { class: "bg-base-200 text-sm",
                            td { class: "min-w-36 text-left p-1", "Branch" }
                            td { class: "min-w-36 text-left p-1", "User" }
                            td { class: "min-w-48 text-left p-1", "Creation Date" }
                            th { class: "min-w-12 text-left p-1", "ID" }
                        }
                    }
                    tbody {
                        for branch_display_data in branches_display_data {
                            {
                                let creator_email = user_emails_by_id.get(&branch_display_data.branch.user_id).cloned();
                                rsx! {
                                    branch_row {
                                        send_workspace_msg,
                                        workspace_resource,
                                        workspace_dir,
                                        rename_name,
                                        parent_branch: parent_branch.clone(),
                                        branch_display_data,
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

fn branch_row(
    send_workspace_msg: Action<(Message,), ()>,
    workspace_dir: ReadStore<PathBuf>,
    workspace_resource: WorkspaceResource,
    rename_name: Signal<String>,
    parent_branch: Branch,
    branch_display_data: BranchDisplayData,
    creator_email: Option<String>,
) -> Element {
    let branch_id= branch_display_data.branch.branch_id.clone();
    let branch_name = branch_display_data.branch.name.clone();
    let tr_text_class = if parent_branch.branch_id == branch_display_data.branch.branch_id {
        "font-bold".to_string()
    } else {
        String::new()
    };

    rsx! {
        tr { class: tr_text_class,
            td { class: "min-w-36 p-0",
                branch_context_menu {
                    send_workspace_msg,
                    workspace_resource,
                    workspace_dir,
                    branch_id: branch_id.clone(),
                    branch_name: branch_name.clone(),
                    cell_value: branch_name.clone(),
                }
            }
            td { class: "min-w-36 p-0",
                branch_context_menu {
                    send_workspace_msg,
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    branch_id: branch_id.clone(),
                    branch_name: branch_name.clone(),
                    cell_value: creator_email.clone().unwrap_or_else(|| branch_display_data.branch.user_id.to_string()),
                }
            }
            td { class: "min-w-48 p-0",
                branch_context_menu {
                    send_workspace_msg,
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    branch_id: branch_id.clone(),
                    branch_name: branch_name.clone(),
                    cell_value: branch_display_data.branch.creation_time.to_string(),
                }
            }
            td { class: "min-w-12 p-0",
                branch_context_menu {
                    send_workspace_msg,
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    branch_id: branch_id.clone(),
                    branch_name: branch_name.clone(),
                    cell_value: branch_id.0.to_string(),
                }
            }
        }
    }
}

#[component]
fn branch_context_menu(
    send_workspace_msg: Action<(Message,), ()>,
    workspace_resource: WorkspaceResource,
    workspace_dir: ReadStore<PathBuf>,
    branch_id: BranchId,
    branch_name: String,
    cell_value: String
) -> Element {
    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                div { class: "p-0.5",
                    { cell_value }
                }
            }
            ContextMenuContent {
                class: "py-1 bg-base-200 rounded-sm border-1 font-normal",
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 0usize,
                    value: branch_id.0.to_string(),
                    on_select: move |branch_id_str: String| {
                        // component_state.set(ComponentState::SwitchingBranch);

                        // let branch_id = BranchId(Uuid::parse_str(&branch_id_str).expect("Could not parse BranchId"));
                        // let workspace_dir = on_select_workspace_dir.clone();
                        // let mut local_config = (*local_config).clone();
                        // async move {
                        //     if let Err(err) = switch_to_commit(&mut local_config, &*workspace_dir.read(), &branch_id).await {
                        //         error!("Could not switch to branch: {:?}", err);
                        //         component_state.set(ComponentState::SwitchedBranch(Err(err)));
                        //         return;
                        //     };

                        //     component_state.set(ComponentState::SwitchedBranch(Ok(())));
                        //     workspace_resource.restart();
                        // }
                    },
                    "Switch to branch"
                }
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 1usize,
                    value: "".to_string(),
                    on_select: move |_| {  },
                    "Rename Branch"
                }
            }
        }
    }
}
