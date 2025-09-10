use std::path::PathBuf;

use common::workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::{pending::{get_pending_files, update_pending_file_selection, update_pending_file_selections}, undo::undo}, workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};

use crate::components::pendingitem;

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
    let workspace_dir_pending = workspace_dir.clone();
    let response = use_resource(move || {
        let _ = workspace_resource();
        
        let workspace_dir_pending = workspace_dir_pending.clone();
        async move { 
            let pending_files = match get_pending_files(&workspace_dir_pending).await {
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
    
    let Some(pending_files) = response.cloned() else { return rsx! { }; };
    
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
            button { class: "btn col-span-2", "Refresh" },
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

#[component]
fn pending_item_group(
    workspace_dir: PathBuf,
    group_name: String, 
    badge_class: String, 
    badge_letter: String,
    pending_files: Vec<PendingFile>,
) -> Element {
    if pending_files.len() <= 0 { return rsx! {} };

    let mut workspace_resource = use_context::<Resource<Workspace>>();

    let all_selected = pending_files.iter().all(|p| p.selected);

    let on_select_all_workspace_dir = workspace_dir.clone();
    let on_select_all_workspace_pending_files = pending_files.clone();
    let on_select_all = move |e:Event<FormData>| {
        e.prevent_default();
        let on_select_all_workspace_dir = on_select_all_workspace_dir.clone();
        let on_select_all_workspace_pending_files = on_select_all_workspace_pending_files.clone();
        let pending_files = on_select_all_workspace_pending_files.iter().map(|p| p.path.clone()).collect();
        spawn(async move {
            let _ = update_pending_file_selections(&on_select_all_workspace_dir, !all_selected, pending_files).await;
            workspace_resource.restart();
        });
    };    
    
    rsx! {
        Collapsible {
            CollapsibleTrigger {
                div { class: "flex flex-row px-1 gap-2 justify-center items-center",
                arrow_up_down { },
                input { r#type: "checkbox", oninput: on_select_all, onclick: move |e| { e.stop_propagation(); }, class: "checkbox checkbox-xs", checked: all_selected },
                div { class: format!("badge badge-xs font-medium {badge_class}"), { badge_letter } },                  
                { group_name },
            }
        },
        
            CollapsibleContent {
                if pending_files.len() > 0usize {
                    ul { class: "list",
                        for pending_file in pending_files {
                            li { class: "list-row py-0.5 pl-13",
                                pendingitem::pending_item {
                                    workspace_dir: workspace_dir.clone(),
                                    pending_item: pending_file,
                                },
                            },
                        }
                    }
                }
            }
        }
    }
}


#[component]
fn arrow_up_down() -> Element {
    rsx! {
        svg {
            class: "size-4",
            fill: "currentColor",
            view_box: "0 0 16 16",
            xmlns: "http://www.w3.org/2000/svg",
            path {
                clip_rule: "evenodd",
                d: "M13.78 10.47a.75.75 0 0 1 0 1.06l-2.25 2.25a.75.75 0 0 1-1.06 0l-2.25-2.25a.75.75 0 1 1 1.06-1.06l.97.97V5.75a.75.75 0 0 1 1.5 0v5.69l.97-.97a.75.75 0 0 1 1.06 0ZM2.22 5.53a.75.75 0 0 1 0-1.06l2.25-2.25a.75.75 0 0 1 1.06 0l2.25 2.25a.75.75 0 0 1-1.06 1.06l-.97-.97v5.69a.75.75 0 0 1-1.5 0V4.56l-.97.97a.75.75 0 0 1-1.06 0Z",
                fill_rule: "evenodd",
            }
        }
    }
}

