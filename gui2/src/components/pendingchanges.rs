use std::path::PathBuf;

use common::{client::commit::commit, localconfig::localconfig::LocalConfig, workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::{pending::{get_pending_files, update_pending_comment, update_pending_file_selection, update_pending_file_selections}, undo::undo}, workspace::Workspace}};
use dioxus::{logger::tracing, prelude::*};

use crate::components::pendingitemgroup::pending_item_group;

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
    workspace_resource: Resource<Option<Workspace>>,
     workspace_dir: PathBuf
) -> Element {        
    let Some(local_config) = use_context::<Resource<LocalConfig>>()() else {return rsx! { } };
    
    let pending_changes_resource_workspace_dir = workspace_dir.clone();
    let pending_changes_resource = use_resource(move || {        
        let _ = workspace_resource();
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
                    PendindFileType::RenamedAndChanged(file_id) => {},
                }
                result.all_files.push(pending_file);
            }
            
            result
        }
    });

    let Some(pending_changes) = pending_changes_resource.cloned() else { return rsx !{ }; };

    let on_refresh = move |e: Event<MouseData>| {
        e.prevent_default();
        workspace_resource.restart();
    };

    let workspace_dir_on_commit = workspace_dir.clone();
    let on_commit = move |e: Event<MouseData>| {
        let Some(Some(workspace)) = workspace_resource() else { return; };
        let local_config = local_config.clone();
        let workspace_dir_on_commit = workspace_dir_on_commit.clone();
        e.prevent_default();
        spawn(async move {
            let _ = commit(&local_config, workspace.pending_comment, &workspace_dir_on_commit).await;
            workspace_resource.restart();
        });
    };
    
    let workspace_dir_on_undo = workspace_dir.clone();
    let on_undo = move |e: Event<MouseData>| {
        e.prevent_default();
        let workspace_dir_on_undo = workspace_dir_on_undo.clone();
        spawn(async move {
            let _ = undo(workspace_dir_on_undo).await;
            workspace_resource.restart();
        });
    };
    
    let workspace_dir_pending_comment = workspace_dir.clone();
    let on_input_pending_comment = move |e: Event<FormData>| {
        e.prevent_default();
        let workspace_dir_pending_comment = workspace_dir_pending_comment.clone();
        spawn(async move {
            let _ = update_pending_comment(&workspace_dir_pending_comment, e.value()).await;
            workspace_resource.restart();
        });
    };

    rsx! {
        div { class: "grid grid-cols-12 w-full max-w-full gap-1",
            button { onclick: on_refresh, class: "btn col-span-2", "Refresh" },
            button { onclick: on_commit, class: "btn col-span-2", "Commit" },
            button { onclick: on_undo, class: "btn col-span-2 col-start-11", "Undo" },
        },
        textarea { oninput: on_input_pending_comment, class: "textarea textarea-info w-full", placeholder: "Comment" },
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
