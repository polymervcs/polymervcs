use std::{collections::HashMap, path::PathBuf, str::FromStr};

use common::{client::{CommitDisplayData, FindCommitsAndDisplayData, commit::edit_commit_message, findcommits::find_commits_and_display_data, findusers::find_users, switchtocommit::{switch_to_commit, SwitchHasPendingChangesError}}, db::{commit::{Commit, CommitId}, manytomany::ancestry::Ancestry, user::UserId}, open_db};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::{modal, operationmodal::{operation_modal, operation_modal_error}}, hooks::useworkspaceresource::WorkspaceResource, localconfig::use_local_config};

#[derive(Debug)]
enum ComponentState {
    None,
    SwitchingCommit,
    SwitchedCommit(Result<(), anyhow::Error>),
    EditingMessage,
    EditedMessage(Result<(), anyhow::Error>),
}

#[derive(Clone, PartialEq)]
enum CommitModal {
    None,
    EditMessage(CommitId, String),
}

#[component]
pub fn commits(
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    parent_commit: Option<Commit>,
    switch_in_progress: Signal<bool>,
) -> Element {


    let mut component_state = use_signal(|| ComponentState::None);
    let mut commit_modal = use_signal(|| CommitModal::None);
    let mut edit_message = use_signal(|| String::new());

    let commits_resource_workspace_dir = workspace_dir.clone();
    let mut commits_display_data_resource = use_resource(move || {
        let workspace_dir = commits_resource_workspace_dir.clone();
        async move {
            let commits_display_data = match find_commits_and_display_data(&workspace_dir).await {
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

    let users_resource_workspace_dir = workspace_dir.clone();
    let user_emails_by_id = use_resource(move || {
        let workspace_dir = users_resource_workspace_dir.clone();
        async move {
            match find_users(&workspace_dir).await {
                Ok(users) => users.into_iter().map(|user| (user.id, user.email)).collect(),
                Err(err) => {
                    debug!("Error getting users for creator emails: {:?}", err);
                    HashMap::<UserId, String>::new()
                }
            }
        }
    });
    let user_emails_by_id = user_emails_by_id.suspend()?.cloned();

    let edit_message_workspace_dir = workspace_dir.clone();
    let onconfirmeditmessage = move |_| {
        let workspace_dir = edit_message_workspace_dir.clone();
        async move {
            let CommitModal::EditMessage(commit_id, _) = commit_modal.cloned() else { return; };
            let message = edit_message.cloned();

            commit_modal.set(CommitModal::None);
            component_state.set(ComponentState::EditingMessage);

            match edit_commit_message(commit_id, message, &workspace_dir).await {
                Ok(()) => {
                    component_state.set(ComponentState::None);
                    commits_display_data_resource.restart();
                    workspace_resource.restart();
                },
                Err(err) => {
                    debug!("Error Editing Commit Message: {:?}", err);
                    component_state.set(ComponentState::EditedMessage(Err(err)));
                },
            }
        }
    };

    rsx! {
        match &*component_state.read() {
            ComponentState::SwitchingCommit => rsx! {
                operation_modal { operation: "Switching Commit".to_string() }
            },
            ComponentState::SwitchedCommit(Err(err)) => {
                let error = if err.downcast_ref::<SwitchHasPendingChangesError>().is_some() {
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
            ComponentState::EditingMessage => rsx! {
                operation_modal { operation: "Changing Commit Message".to_string() }
            },
            ComponentState::EditedMessage(Err(err)) => rsx! {
                operation_modal_error {
                    operation: "Changing Commit Message".to_string(),
                    error: format!("{:?}", err),
                    onclose: move || {
                        component_state.set(ComponentState::None);
                    },
                }
            },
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
                            {
                                let creator_email = user_emails_by_id.get(&commit_display_data.user_id).cloned();
                                rsx! {
                                    commit_row {
                                        workspace_dir: workspace_dir.clone(),
                                        workspace_resource,
                                        switch_in_progress,
                                        component_state,
                                        commit_modal,
                                        edit_message,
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
        if let CommitModal::EditMessage(_, current_message) = commit_modal.cloned() {
            modal::modal {
                onclose: move || commit_modal.set(CommitModal::None),
                header: rsx! { "Change Message" },
                body: rsx! {
                    div { class: "flex flex-col gap-4",
                        p { class: "text-xs opacity-70", "Was: \"{current_message}\"" }
                        textarea {
                            class: "textarea textarea-bordered w-full",
                            rows: "4",
                            value: "{edit_message.read()}",
                            oninput: move |e| edit_message.set(e.value()),
                        }
                        button {
                            class: "btn btn-primary self-end",
                            r#type: "button",
                            disabled: edit_message.read().trim().is_empty(),
                            onclick: onconfirmeditmessage,
                            "Save"
                        }
                    }
                },
            }
        }
    }
}

#[component]
fn commit_row(
    workspace_dir: PathBuf,
    workspace_resource: WorkspaceResource,
    switch_in_progress: Signal<bool>,
    component_state: Signal<ComponentState>,
    commit_modal: Signal<CommitModal>,
    edit_message: Signal<String>,
    parent_commit_id: Option<CommitId>,
    commit_display_data: CommitDisplayData,
    creator_email: Option<String>,
) -> Element {
    let commit_id= commit_display_data.commit_id.clone();
    let message = commit_display_data.message.clone();
    let tr_text_class = if let Some(parent_commit_id) = parent_commit_id && parent_commit_id == commit_display_data.commit_id {
        "font-bold".to_string()
    } else {
        String::new()
    };

    rsx! {
        tr { class: tr_text_class,
            td { class: "min-w-12 p-1",
                commit_context_menu {
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_modal,
                    edit_message,
                    commit_id,
                    message: message.clone(),
                    cell_value: commit_id.0.to_string(),
                }
            }
            td { class: "min-w-36 p-1",
                commit_context_menu {
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_modal,
                    edit_message,
                    commit_id,
                    message: message.clone(),
                    cell_value: creator_email.clone().unwrap_or_else(|| commit_display_data.user_id.to_string()),
                }
            }
            td { class: "min-w-84 p-1",
                commit_context_menu {
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_modal,
                    edit_message,
                    commit_id,
                    message: message.clone(),
                    cell_value: commit_display_data.message,
                }
            }
            td { class: "min-w-36 p-1",
                commit_context_menu {
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_modal,
                    edit_message,
                    commit_id,
                    message: message.clone(),
                    cell_value: commit_display_data.branch_name,
                }
            }
            td { class: "min-w-48 p-1",
                commit_context_menu {
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                    switch_in_progress,
                    component_state,
                    commit_modal,
                    edit_message,
                    commit_id,
                    message: message.clone(),
                    cell_value: commit_display_data.creation_time.to_string(),
                }
            }
        }
    }
}

#[component]
fn commit_context_menu(
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    switch_in_progress: Signal<bool>,
    component_state: Signal<ComponentState>,
    mut commit_modal: Signal<CommitModal>,
    mut edit_message: Signal<String>,
    commit_id: CommitId,
    message: String,
    cell_value: String
) -> Element {
    let local_config = use_local_config();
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
                        let mut config = local_config.cloned();
                        async move {
                            if let Err(err) = switch_to_commit(
                                    &mut config,
                                    &workspace_dir,
                                    &commit_id,
                                )
                                .await
                            {
                                error!("Could not switch to branch: {:?}", err);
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
                    on_select: move |_: String| {
                        edit_message.set(message.clone());
                        commit_modal.set(CommitModal::EditMessage(commit_id, message.clone()));
                    },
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
                        async move {
                            let mut db = open_db(&workspace_dir).await.unwrap();
                            let commit = Commit::filter_by_commit_id(&commit_id).first().exec(&mut db).await.unwrap().unwrap();
                            let mut decendents = vec![];
                            let _ = Ancestry::get_decendents(&mut db, &commit.root_file_id, &mut decendents, true).await;
                            println!(" ");
                            println!(" ");
                            for ancestry in decendents {
                                println!("{:?}", ancestry)
                            }
                        }
                    },
                    "Print Ancestries"
                }
            }
        }
    }
}
