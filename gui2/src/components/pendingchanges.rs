use std::path::PathBuf;

use common::workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::{pending::{get_pending_files, update_pending_file_selection, update_pending_file_selections}, undo::undo}, workspace::Workspace};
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
pub fn pending_changes(workspace_resource: Resource<Workspace>, workspace_dir: PathBuf) -> Element {    
    let response = use_resource_pending_files(workspace_resource, workspace_dir.clone());
    
    let Some(pending_files) = response.cloned() else { return rsx! { }; };
    
    let on_refresh = move |e: Event<MouseData>| {
        e.prevent_default();
        workspace_resource.restart();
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

    rsx! {
        div { class: "grid grid-cols-12 w-full max-w-full gap-1",
            button { onclick: on_refresh, class: "btn col-span-2", "Refresh" },
            button { class: "btn col-span-2", "Commit" },
            button { onclick: on_undo, class: "btn col-span-2 col-start-11", "Undo" },
        },
        textarea { class: "textarea textarea-info w-full", placeholder: "Comment" },
        pending_item_group {
            workspace_dir: workspace_dir.clone(),
            group_name: "Changed items".to_string(),
            badge_class: "badge-info".to_string(),
            badge_letter: "C".to_string(),
            pending_files: pending_files.changed_files,
        },
        pending_item_group {
            workspace_dir: workspace_dir.clone(),
            group_name: "Added items".to_string(),
            badge_class: "badge-primary".to_string(),
            badge_letter: "A".to_string(),
            pending_files: pending_files.added_files,
        },
        pending_item_group {
            workspace_dir: workspace_dir.clone(),
            group_name: "Deleted items".to_string(),
            badge_class: "badge-error".to_string(),
            badge_letter: "D".to_string(),
            pending_files: pending_files.deleted_files,
        },
        pending_item_group {
            workspace_dir: workspace_dir.clone(),
            group_name: "Renamed items".to_string(),
            badge_class: "badge-secondary".to_string(),
            badge_letter: "R".to_string(),
            pending_files: pending_files.renamed_files,
        }
    }
}

fn use_resource_pending_files(workspace_resource: Resource<Workspace>, workspace_dir: PathBuf) -> Resource<PendingFilesResult> {
    use_resource(move || {
        let _ = workspace_resource();
        
        let workspace_dir = workspace_dir.clone();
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
    })
}

