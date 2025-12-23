use std::path::PathBuf;

use common::{client::commit::commit, db::commit::{Commit, CommitId}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::{pending::get_pending_files, undo::undo}, workspace::Workspace}};
use dioxus::{logger::tracing, prelude::*};
use rand::{distr::Alphanumeric, Rng};

use crate::{components::{modal, pendingitemgroup::pending_item_group}, views::workspace::WorkspaceResource};

#[derive(Debug)]
enum ComponentState {
    None,
    Committing,
    Committed(Result<CommitId, PVCSError>),
    Undoing,
}

#[derive(Debug, Clone, Default)]
struct PendingFilesResult {
    all_files: Vec<PendingFile>,
    added_files: Vec<PendingFile>,
    deleted_files: Vec<PendingFile>,
    changed_files: Vec<PendingFile>,
    renamed_files: Vec<PendingFile>,
}

#[component]
pub fn pending_changes(
    local_config: LocalConfig,
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    mut undo_in_progress: Signal<bool>,
    onclick_create_branch: Callback<Event<MouseData>>,
) -> Element {
    let mut component_state = use_signal(|| ComponentState::None);

    let mut pending_comment = use_signal(|| String::new());

    let pending_changes_resource_workspace_dir = workspace_dir.clone();
    let pending_changes = use_resource(move || {
        let _ = workspace_resource.read();
        let workspace_dir = pending_changes_resource_workspace_dir.clone();
        async move { 
            let pending_files = match get_pending_files(&workspace_dir).await {
                Ok(pending) => pending,
                Err(err) => {
                    tracing::debug!("Error getting pending files: {:?}", err);
                    vec![]
                }
            };
            
            let mut result = PendingFilesResult::default();
            for pending_file in pending_files {
                match pending_file.pending_file_type {
                    PendindFileType::Add        => result.added_files.push(pending_file.clone()),
                    PendindFileType::Delete(_)  => result.deleted_files.push(pending_file.clone()),
                    PendindFileType::Changed(_) => result.changed_files.push(pending_file.clone()),
                    PendindFileType::Renamed(_) => result.renamed_files.push(pending_file.clone()),
                    PendindFileType::RenamedAndChanged(_) => {},
                }
                result.all_files.push(pending_file);
            }
            
            result
        }
    }).suspend()?.cloned();

    let onclick_refresh = move |e: Event<MouseData>| {
        e.prevent_default();
        workspace_resource.restart();
    };

    let onclick_commit_workspace_dir = workspace_dir.clone();
    let onclick_commit_local_config = local_config.clone();
    let onclick_commit = move |e: Event<MouseData>| {
        // Dioxus form submission is inconsistent between web & desktop
        // Must call prevent_default() immediately and synchronously
        e.prevent_default();
        component_state.set(ComponentState::Committing);
        let local_config = onclick_commit_local_config.clone();
        let workspace_dir = onclick_commit_workspace_dir.clone();
        async move {
            match commit(&local_config, pending_comment.cloned(), &workspace_dir).await {
                Ok(commit_id) => {
                    component_state.set(ComponentState::Committed(Ok(commit_id)));
                    pending_comment.set(String::new());
                    workspace_resource.restart();
                },
                Err(err) => {
                    component_state.set(ComponentState::Committed(Err(err)));
                },
            }
        }
    };
    
    let onclick_undo_workspace = workspace_dir.clone();
    let onclick_undo = move |e: Event<MouseData>| {
        e.prevent_default();
        let workspace_dir = onclick_undo_workspace.clone();
        undo_in_progress.set(true);
        component_state.set(ComponentState::Undoing);
        async move {
            let _ = undo(workspace_dir).await;
            component_state.set(ComponentState::None);
            undo_in_progress.set(false);
            workspace_resource.restart();
        }
    };

    let oninput_pending_comment = move |e: Event<FormData>| {
        e.prevent_default();
        pending_comment.set(e.value());
    }; 

    rsx! {
        match &*component_state.read() {
            ComponentState::Committing => rsx! { committing_modal { } },
            ComponentState::Committed(Err(err)) => rsx! { 
                commit_error_modal {
                    err_str: format!("{:?}", err),
                    onclose: move || { component_state.set(ComponentState::None); }
                } 
            },
            ComponentState::Undoing => rsx! { undoing_modal { } },
            _ => rsx! { }
        }
        div { class: "grid grid-cols-1 gap-2",
            div { class: "grid grid-cols-12 w-full max-w-full gap-1",
                button { onclick: onclick_refresh, class: "btn col-span-2", "Refresh" },
                button { onclick: onclick_commit, class: "btn btn-primary col-span-2", "Commit" },
                button { onclick: move |e| onclick_create_branch.call(e), class: "btn col-span-2 col-start-6", "Create Branch" },
                button { onclick: onclick_undo, class: "btn btn-error col-span-2 col-start-11", "Undo" },
            },
            textarea { oninput: oninput_pending_comment, class: "textarea textarea-info w-full border-primary border-2 rounded-lg", placeholder: "Comment" },
            pending_item_group {
                workspace_resource,
                workspace_dir: workspace_dir.clone(),
                group_name: "Changed items".to_string(),
                badge_class: "badge-info".to_string(),
                badge_letter: "C".to_string(),
                pending_files: pending_changes.changed_files,
            },
            pending_item_group {
                workspace_resource,
                workspace_dir: workspace_dir.clone(),
                group_name: "Added items".to_string(),
                badge_class: "badge-primary".to_string(),
                badge_letter: "A".to_string(),
                pending_files: pending_changes.added_files,
            },
            pending_item_group {
                workspace_resource,
                workspace_dir: workspace_dir.clone(),
                group_name: "Deleted items".to_string(),
                badge_class: "badge-error".to_string(),
                badge_letter: "D".to_string(),
                pending_files: pending_changes.deleted_files,
            },
            pending_item_group {
                workspace_resource,
                workspace_dir: workspace_dir.clone(),
                group_name: "Renamed items".to_string(),
                badge_class: "badge-secondary".to_string(),
                badge_letter: "R".to_string(),
                pending_files: pending_changes.renamed_files,
            }
        }
    }
}


#[component]
fn committing_modal() -> Element {
    let id: String = rand::rng().sample_iter(Alphanumeric)
        .take(7)
        .map(char::from)
        .collect();
    
    rsx! {
        input { class: "modal-toggle", id: id.clone(), r#type: "checkbox", checked: true }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex flex-row f-full m-auto gap-2",
                    "Committing",
                    span { class: "loading loading-xs loading-spinner text-primary" },
                },
            }
        }
    }
}

#[component]
fn commit_error_modal(err_str: String, onclose: Callback) -> Element {
    let id: String = rand::rng().sample_iter(Alphanumeric)
        .take(7)
        .map(char::from)
        .collect();
    
    rsx! {
        input { oninput: move |_| { onclose(()) }, class: "modal-toggle", id: id.clone(), r#type: "checkbox", checked: true }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex flex-row w-full",
                    div { class: "grow text-2xl", 
                        "Commit Error"
                    },
                    label { class: "btn btn-sm btn-circle btn-neutral", r#for: id.clone(), "x" }
                }          
                hr { class: "h-px my-6 border-0 bg-error" }      
                div { class: "text-sm",
                    { err_str }
                }
            }
        }
    }
}

#[component]
fn undoing_modal() -> Element {
    let id: String = rand::rng().sample_iter(Alphanumeric)
        .take(7)
        .map(char::from)
        .collect();
    
    rsx! {
        input { class: "modal-toggle", id: id.clone(), r#type: "checkbox", checked: true }
        div { class: "modal", role: "dialog",
            div { class: "modal-box w-11/12 max-w-full overflow-visible",
                div { class: "flex flex-row f-full m-auto gap-2",
                    "Undoing pending changes",
                    span { class: "loading loading-xs loading-spinner text-primary" },
                },
            }
        }
    }
}