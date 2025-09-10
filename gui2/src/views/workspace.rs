use std::path::PathBuf;

use common::{db::user::UserId, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::workspace::Workspace};
use dioxus::prelude::*;
use url::Url;

use crate::{components::{branches, commits, pendingchanges}, workspacewatcher};

#[component]
pub fn workspace(user_id: UserId, url: Url, dir: PathBuf) -> Element {
    let workspace_dir = dir.clone();
    let workspace = use_resource(move || {
        let workspace_dir = workspace_dir.clone();
        async move {
            let workspace_db = open_workspace_db(&workspace_dir).await.unwrap();
            common::get_workspace(&workspace_db).unwrap()
        }
    });

    use_context_provider(|| workspace);
    let workspace_resource = use_context::<Resource<Workspace>>();

    let watcher_dir = dir.clone();
    use_hook(|| {spawn( async move {
        let _ = workspacewatcher::watch(watcher_dir, workspace_resource).await;
    })});

    let Some(_workspace) = (*workspace.read()).clone() else { return rsx! { }; };

    rsx! {
        div { class: "tabs tabs-border",
            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Pending Changes", checked: true },
            div { class: "tab-content p-1",
                pendingchanges::pending_changes { workspace_resource, workspace_dir: dir }
            },

            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Branches" },
            div { class: "tab-content", 
                branches::branches {  }
            },

            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Commits" },
            div { class: "tab-content", 
                commits::commits {  }
            },
        }
    }
}