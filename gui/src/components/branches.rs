use std::{path::PathBuf, rc::Rc};

use common::{client::{BranchDisplayData, findbranches::find_branches_and_display_data, switchtocommit::switch_to_commit}, db::branch::{Branch, BranchId}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};
use uuid::Uuid;

use crate::{components::operationmodal::{operation_modal, operation_modal_error}, views::workspace::WorkspaceResource};

#[derive(Debug)]
enum ComponentState {
    None,
    SwitchingBranch,
    SwitchedBranch(Result<(), PVCSError>),
}

#[component]
pub fn branches(
    local_config: Rc<LocalConfig>,
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    parent_branch: Branch,
) -> Element {
    let mut component_state = use_signal(|| ComponentState::None);
    let branches_resource_workspace_dir = workspace_dir.clone();
    let branches_display_data_resource = use_resource(move || {
        let workspace_dir = branches_resource_workspace_dir.clone();
        async move {
            match find_branches_and_display_data(&workspace_dir).await {
                Ok(branches_display_data) => branches_display_data,
                Err(err) => {
                    tracing::debug!("Error getting branches display data: {:?}", err);
                    vec![]
                }
            }
        }
    });

    let branches_display_data = branches_display_data_resource.suspend()?.cloned();

    rsx! {
        match &*component_state.read() {
            ComponentState::SwitchingBranch => rsx! {
                operation_modal {
                    operation: "Switching Branch".to_string()
                }
            },
            ComponentState::SwitchedBranch(Err(err)) => {
                let error = if let PVCSError::SwitchHasPendingChangesError = err {
                    "Cannot switch to branch while workspace has pending changes.".to_string()
                } else {
                    format!("{:?}", err)
                };
                rsx! {
                    operation_modal_error {
                        operation: "Switching Branch".to_string(),
                        error,
                        onclose: move || { component_state.set(ComponentState::None); },
                    }
                }
            },
            _ => rsx! { }
        },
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
                            branch_row {
                                local_config: local_config.clone(),
                                workspace_resource,
                                workspace_dir: workspace_dir.clone(),
                                component_state,
                                parent_branch: parent_branch.clone(),
                                branch_display_data,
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
    local_config: Rc<LocalConfig>,
    workspace_dir: PathBuf,
    workspace_resource: WorkspaceResource,
    component_state: Signal<ComponentState>,
    parent_branch: Branch,
    branch_display_data: BranchDisplayData,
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
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    component_state,
                    branch_id: branch_id.clone(),
                    cell_value: branch_name,
                }
            }
            td { class: "min-w-36 p-0",
                branch_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    component_state,
                    branch_id: branch_id.clone(),
                    cell_value: "[PLACEHOLDER]",
                }
            }
            td { class: "min-w-48 p-0",
                branch_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    component_state,
                    branch_id: branch_id.clone(),
                    cell_value: branch_display_data.branch.creation_time.0.to_string(),
                }
            }
            td { class: "min-w-12 p-0",
                branch_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    component_state,
                    branch_id: branch_id.clone(),
                    cell_value: branch_id.0.to_string(),
                }
            }
        }
    }
}

#[component]
fn branch_context_menu(
    local_config: Rc<LocalConfig>,
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    component_state: Signal<ComponentState>,
    branch_id: BranchId,
    cell_value: String
) -> Element {
    let on_select_workspace_dir = workspace_dir.clone();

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
                        //     if let Err(err) = switch_to_commit(&mut local_config, &workspace_dir, &branch_id).await {
                        //         tracing::error!("Could not switch to branch: {:?}", err);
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
                    on_select: |_: String| { },
                    "Rename"
                }
            }
        }
    }
}
