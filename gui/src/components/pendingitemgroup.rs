use std::path::PathBuf;

use common::{pvcserror::PVCSError, workspace::{manytomany::pendingfile::PendingFile, op::pending::update_pending_file_selections, workspace::Workspace}};
use dioxus::prelude::*;
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};

use crate::components::pendingitem;

#[component]
pub fn pending_item_group(
    workspace_resource: Resource<Result<Workspace, PVCSError>>,
    workspace_dir: PathBuf,
    group_name: String, 
    badge_class: String, 
    badge_letter: String,
    pending_files: Vec<PendingFile>,
) -> Element {
    if pending_files.len() <= 0 { return rsx! {} };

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
                                    workspace_resource,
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