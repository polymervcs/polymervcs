use std::path::PathBuf;

use common::{workspace::manytomany::pendingfile::PendingFile, workspace_relative_path};
use dioxus::prelude::*;

#[component]
pub fn pending_item(workspace_dir: PathBuf, pending_item: PendingFile) -> Element {
    let path = workspace_relative_path(&workspace_dir, &pending_item.path.into()).to_str().unwrap().to_string();
    
    let on_select_one = move |e:Event<MouseData>| {
        e.stop_propagation();
    };
    
    rsx! {
        div { class: "flex flex-row gap-2",
            input { r#type: "checkbox", onclick: on_select_one, class: "checkbox checkbox-sm" },
            { path }
        }
    }
}