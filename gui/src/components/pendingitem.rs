use std::path::PathBuf;

use common::{pvcserror::PVCSError, workspace::{manytomany::pendingfile::PendingFile, op::pending::update_pending_file_selection, workspace::Workspace}, workspace_relative_path};
use dioxus::prelude::*;

#[component]
pub fn pending_item(
    workspace_resource: Resource<Result<Workspace, PVCSError>>,
    workspace_dir: PathBuf,
    pending_item: PendingFile
) -> Element {   
    let path = workspace_relative_path(&workspace_dir, &pending_item.path.clone().into()).to_str().unwrap().to_string();
    
    let on_select_pending_item = pending_item.clone();
    let on_select = move |e:Event<FormData>| {
        e.prevent_default();
        let workspace_dir = workspace_dir.clone();
        let on_select_pending_item = on_select_pending_item.clone();
        spawn(async move {
            let _ = update_pending_file_selection(&workspace_dir, !on_select_pending_item.selected, on_select_pending_item.path).await;
            workspace_resource.restart();
        });
    };
    
    rsx! {
        div { class: "flex flex-row gap-2",
            input {
                r#type: "checkbox", 
                oninput: on_select, 
                onclick: move |e| { e.stop_propagation() }, 
                class: "checkbox checkbox-sm",
                checked: pending_item.selected,
            },
            { path }
        }
    }
}