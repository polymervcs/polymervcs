use std::path::PathBuf;

use common::{client::commit::commit, localconfig::localconfig::LocalConfig, workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::{pending::{get_pending_files, update_pending_comment}, undo::undo}, workspace::Workspace}};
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
    local_config: LocalConfig,
    workspace_resource: Resource<Option<Workspace>>,
    workspace_dir: PathBuf,
) -> Element {   
    let pending_changes_resource_workspace_dir = workspace_dir.clone();
    let pending_changes = use_resource(move || {        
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
    let onclick_commit = move |e: Event<MouseData>| {
        let Some(Some(workspace)) = workspace_resource() else { return; };
        let local_config = local_config.clone();
        let workspace_dir = onclick_commit_workspace_dir.clone();
        e.prevent_default();
        spawn(async move {
            let _ = commit(&local_config, workspace.pending_comment, &workspace_dir).await;
            workspace_resource.restart();
        });
    };
    
    let onclick_undo_workspace = workspace_dir.clone();
    let onclick_undo = move |e: Event<MouseData>| {
        e.prevent_default();
        let workspace_dir = onclick_undo_workspace.clone();
        spawn(async move {
            let _ = undo(workspace_dir).await;
            workspace_resource.restart();
        });
    };
    
    let oninput_pending_comment_workspace_dir = workspace_dir.clone();
    let oninput_pending_comment = move |e: Event<FormData>| {
        e.prevent_default();
        let workspace_dir = oninput_pending_comment_workspace_dir.clone();
        spawn(async move {
            let _ = update_pending_comment(&workspace_dir, e.value()).await;
            workspace_resource.restart();
        });
    };

    rsx! {
        div { class: "grid grid-cols-12 w-full max-w-full gap-1",
            button { onclick: onclick_refresh, class: "btn col-span-2", "Refresh" },
            button { onclick: onclick_commit, class: "btn col-span-2", "Commit" },
            button { onclick: onclick_undo, class: "btn col-span-2 col-start-11", "Undo" },
        },
        textarea { oninput: oninput_pending_comment, class: "textarea textarea-info w-full", placeholder: "Comment" },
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
