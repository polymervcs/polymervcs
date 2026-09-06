use std::path::PathBuf;

use common::workspace::{manytomany::pendingfile::PendingFile, op::pending::update_pending_file_selections};
use dioxus::prelude::*;
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};

use crate::{components::{icons, pendingitem}, hooks::useworkspaceresource::WorkspaceResource};

#[component]
pub fn pending_item_group(
    workspace_resource: WorkspaceResource,
    workspace_dir: PathBuf,
    group_name: String, 
    badge_class: String, 
    badge_letter: String,
    pending_files: Vec<PendingFile>,
    #[props(default)]
    default_open: bool,
    #[props(default)]
    on_open_change: Callback<bool>,
) -> Element {
    if pending_files.len() <= 0 { return rsx! {} };

    let all_selected = pending_files.iter().all(|p| p.selected);

    let on_select_all_workspace_dir = workspace_dir.clone();
    let on_select_all_workspace_pending_files = pending_files.clone();
    let on_select_all = move |e:Event<FormData>| {
        e.prevent_default();
        let on_select_all_workspace_dir = on_select_all_workspace_dir.clone();
        let on_select_all_workspace_pending_files = on_select_all_workspace_pending_files.clone();
        let pending_files = on_select_all_workspace_pending_files.iter().map(|p| p.file_path.clone()).collect();
        spawn(async move {
            let _ = update_pending_file_selections(&on_select_all_workspace_dir, !all_selected, pending_files).await;
            workspace_resource.restart();
        });
    };    
    
    rsx! {
        Collapsible {
            default_open,
            on_open_change,
            CollapsibleTrigger {
                div { class: "flex flex-row px-1 gap-2 justify-center items-center",
                    icons::arrowsupdown::arrows_up_down { },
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
