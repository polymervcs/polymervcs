use std::path::PathBuf;

use common::{db::user::UserId, get_workspace, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace_db, workspace::workspace::Workspace};
use dioxus::{core::use_drop, logger::tracing, prelude::*};
use futures::StreamExt;
use notify::{RecursiveMode, Watcher};
use url::Url;

use crate::{components::{branches, commits, pendingchanges}, workspacewatcher};

#[component]
pub fn workspace(
    workspace_resource: Resource<Option<Workspace>>,
    user_id: UserId,
    url: Url,
    dir: PathBuf
) -> Element {
    let mut local_config_resource = use_context::<Resource<LocalConfig>>();
    let Some(mut local_config) = local_config_resource() else {return rsx! { } };

    // let workspace_resource = use_context::<Resource<Option<Workspace>>>();
    // let Some(Some(workspace)) = workspace_resource() else {return rsx! { } };

    // let mut watcher = workspacewatcher::watch(dir.clone(), workspace_resource).unwrap();
    
    // use_hook(|| {
    //     watcher.watch(&dir, RecursiveMode::Recursive).unwrap();
    // });
    
    // use_drop(move || {
    //     let _ = watcher.unwatch(&dir);
    // });

    let on_click_home_url = url.clone();
    let on_click_home = move |e: Event<MouseData>| {
        e.prevent_default();
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(on_click_home_url.clone())));
        let _ = local_config.write(&LocalConfig::path());
        local_config_resource.restart();
    };

    rsx! {
        div { class: "tabs tabs-border",
            input { r#type: "radio", onclick: on_click_home, name: "workspace", class: "tab", aria_label: "Home" },
            // input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Home" },
            div { class: "tab-content p-1", },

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