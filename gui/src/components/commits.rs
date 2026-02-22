use std::{path::PathBuf, rc::Rc, str::FromStr};

use common::{client::{CommitDisplayData, FindCommitsAndDisplayData, findcommits::find_commits_and_display_data, switchtocommit::switch_to_commit}, db::{commit::{Commit, CommitId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, localconfig::localconfig::LocalConfig, open_db, pvcserror::PVCSError, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::operationmodal::{operation_modal, operation_modal_error}, views::workspace::WorkspaceResource};

#[derive(Debug)]
enum ComponentState {
    None,
    SwitchingCommit,
    SwitchedCommit(Result<(), PVCSError>),
}

#[component]
pub fn commits(
    local_config: Rc<LocalConfig>,
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    workspace: Rc<Workspace>,
    switch_in_progress: Signal<bool>,
) -> Element {
    let mut component_state = use_signal(|| ComponentState::None);
    let commits_resource_workspace_dir = workspace_dir.clone();
    let commits_display_data_resource = use_resource(move || {
        let workspace_dir = commits_resource_workspace_dir.clone();
        async move {
            let commits_display_data = match find_commits_and_display_data(&workspace_dir).await {
                Ok(c) => c,
                Err(err) => {
                    tracing::debug!("Error getting commits display data: {:?}", err);
                    FindCommitsAndDisplayData::default()
                }
            };

            commits_display_data
        }
    });

    let find_commits_and_display_data = commits_display_data_resource.suspend()?.cloned();
    let parent_commit_id = if let Parent::Commit(commit_id) = workspace.working_parent { Some(commit_id) } else { None };

    rsx! {
        match &*component_state.read() {
            ComponentState::SwitchingCommit => rsx! {
                operation_modal { operation: "Switching Commit".to_string() }
            },
            ComponentState::SwitchedCommit(Err(err)) => {
                let error = if let PVCSError::SwitchHasPendingChangesError = err {
                    "Cannot switch to a commit while workspace has pending changes."
                        .to_string()
                } else {
                    format!("{:?}", err)
                };
                rsx! {
                    operation_modal_error {
                        operation: "Switching Commit".to_string(),
                        error,
                        onclose: move || {
                            component_state.set(ComponentState::None);
                        },
                    }
                }
            }
            _ => rsx! {},
        }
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
                            commit_row {
                                local_config: local_config.clone(),
                                workspace_dir: workspace_dir.clone(),
                                workspace_resource,
                                switch_in_progress,
                                component_state,
                                parent_commit_id,
                                commit_display_data,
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
    local_config: Rc<LocalConfig>,
    workspace_dir: PathBuf,
    workspace_resource: WorkspaceResource,
    switch_in_progress: Signal<bool>,
    component_state: Signal<ComponentState>,
    parent_commit_id: Option<CommitId>,
    commit_display_data: CommitDisplayData,
) -> Element {
    let commit_id= commit_display_data.commit_id.clone();
    let tr_text_class = if let Some(parent_commit_id) = parent_commit_id && parent_commit_id == commit_display_data.commit_id {
        "font-bold".to_string()
    } else {
        String::new()
    };

    rsx! {
        tr { class: tr_text_class,
            td { class: "min-w-12 p-1",
                commit_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_id,
                    cell_value: commit_id.0.to_string(),
                }
            }
            td { class: "min-w-36 p-1",
                commit_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_id,
                    cell_value: "[PLACEHOLDER]",
                }
            }
            td { class: "min-w-84 p-1",
                commit_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_id,
                    cell_value: commit_display_data.message,
                }
            }
            td { class: "min-w-36 p-1",
                commit_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_id,
                    cell_value: commit_display_data.branch_name,
                }
            }
            td { class: "min-w-48 p-1",
                commit_context_menu {
                    local_config: local_config.clone(),
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_id,
                    cell_value: commit_display_data.creation_time.0.to_string(),
                }
            }
        }
    }
}

#[component]
fn commit_context_menu(
    local_config: Rc<LocalConfig>,
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    switch_in_progress: Signal<bool>,
    component_state: Signal<ComponentState>,
    commit_id: CommitId,
    cell_value: String
) -> Element {
    let on_select_workspace_dir = workspace_dir.clone();
    let print_ancestries_workspace_dir = workspace_dir.clone();

    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                div { class: "p-0.5", {cell_value} }
            }
            ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal",
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 0usize,
                    value: commit_id.0.to_string(),
                    on_select: move |commit_id_str: String| {
                        switch_in_progress.set(true);
                        component_state.set(ComponentState::SwitchingCommit);

                        let commit_id = CommitId(
                            u64::from_str(&commit_id_str).expect("Could not parse CommitId"),
                        );
                        let workspace_dir = on_select_workspace_dir.clone();
                        let mut local_config = (*local_config).clone();
                        async move {
                            if let Err(err) = switch_to_commit(
                                    &mut local_config,
                                    &workspace_dir,
                                    &commit_id,
                                )
                                .await
                            {
                                tracing::error!("Could not switch to branch: {:?}", err);
                                component_state.set(ComponentState::SwitchedCommit(Err(err)));
                                return;
                            }
                            component_state.set(ComponentState::SwitchedCommit(Ok(())));
                            switch_in_progress.set(false);
                            workspace_resource.restart();
                        }
                    },
                    "Switch to commit"
                }
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 1usize,
                    value: "".to_string(),
                    on_select: |_: String| {},
                    "Change Message"
                }
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 1usize,
                    value: commit_id.0.to_string(),
                    on_select: move |commit_id_str: String| {
                        let commit_id = CommitId(
                            u64::from_str(&commit_id_str).expect("Could not parse CommitId"),
                        );
                        let workspace_dir = print_ancestries_workspace_dir.clone();
                        let db = open_db(&workspace_dir).unwrap();
                        let db_r = db.r_transaction().unwrap();
                        let commit = Commit::get(&db_r, &commit_id).unwrap().unwrap();
                        let root = Ancestry::get_child(&db_r, &commit.root_file_id)
                            .unwrap()
                            .unwrap();
                        let mut decendents = vec![];
                        let _ = Ancestry::get_decendents(&db_r, &root, &mut decendents, true);
                        println!(" ");
                        println!(" ");
                        for ancestry in decendents {
                            println!("{:?}", ancestry)
                        }
                    },
                    "Print Ancestries"
                }
            }
        }
    }
}
