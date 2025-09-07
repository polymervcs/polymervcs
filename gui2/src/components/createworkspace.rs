use std::path::PathBuf;

use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}};
use dioxus::{logger::tracing, prelude::*};
use url::Url;

use crate::localconfig::LocalConfigState;

#[component]
pub fn create_workspace(selected: Url, user_id: UserId) -> Element {
    let selected = use_signal(|| selected);
    let local_config_state = use_context::<LocalConfigState>();
    let mut create_workspace_dir: Signal<Option<String>> = use_signal(|| None);
    let mut create_workspace_name: Signal<String> = use_signal(|| String::new());
    
    let on_select_dir = move |e: Event<FormData>| async move {
        let Some(dir) = e.files() else { return; };
        let dir = dir.files();
        let Some(dir) = dir.get(0) else { return; };
        create_workspace_dir.set(Some(dir.clone()));
    };

    let on_name = move |e: Event<FormData>| async move {
        create_workspace_name.set(e.value());
    };

    let on_create_workspace = move |e: Event<FormData>| {
        // Dioxus form submission is inconsistent between web & desktop
        // Must call prevent_default() immediately and synchronously
        e.prevent_default();
        spawn(async move {
            use common::client::createworkspace::create_workspace;
            
            tracing::debug!("Creating Workspace");
            let Some(dir) = create_workspace_dir.read().clone() else { return; }; 
            let dir = PathBuf::from(dir);

            tracing::debug!("Selected: {}", selected);
            let selected = selected.read().clone();
            let mut config = local_config_state.local_config.read().clone();
            let name = create_workspace_name.read().clone();

            let Ok(token) = config.get_active_session_access_token() else { return; };
            match create_workspace(&token, &selected, &user_id, &name, &dir,).await {
                Ok(_) => (),
                Err(err) => tracing::debug!("{:?}", err),
            }

            tracing::debug!("Writing To LocalConfig");
            let dir = dir.join(name);
            tracing::debug!("dir: {dir:?}");
            config.workspaces.insert(dir.clone());
            config.sign_in_state = Some(SignInState::ActiveWorkspace(user_id, selected, dir));
            let _ = config.write(&LocalConfig::path());
        });
    };
    
    rsx! {
        form { onsubmit: on_create_workspace, 
            div { class: "grid grid-cols-12 w-full max-w-full gap-6",
                label { class: "label col-span-3", b { "Repository:" } },
                label { class: "label col-span-9", { selected.read().to_string() } },
                
                label { class: "label col-span-3", b { "Workspace Name" } },
                input { r#type: "text", onchange: on_name, class: "label col-span-9", placeholder: "Workspace Name"},    
                
                label { class: "label col-span-3", b { "Parent Directory:" } }
                input { class: "label col-span-8", readonly: true, placeholder: "Choose Parent Directory", value: create_workspace_dir.read().as_deref().unwrap_or(&"") }
                div { class: "col-span-1",
                    label { r#for: "create-workspace-dir", class: "btn btn-neutral", "...",
                        input { r#type: "file", onchange: on_select_dir, directory: true, id: "create-workspace-dir", hidden: true }
                    }
                }
 
                button { r#type: "submit", class: "btn btn-primary col-span-full", "Create Workspace", }
            }            
        }
    }
}