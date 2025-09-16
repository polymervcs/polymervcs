use std::path::PathBuf;
use url::Url;

use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace_db};
use dioxus::prelude::*;

use crate::{components::{createworkspace, modal, servers}};

#[component]
pub fn home(
    local_config_resource: Resource<LocalConfig>,
    user_id: UserId,
    selected: Option<Url>
) -> Element {    
    let Some(local_config) = local_config_resource.cloned() else { return rsx!{ }; };   

    let mut show_create_workspace = use_signal(|| false);
    let has_selection = selected.is_some();

    let open_workspace_selected = selected.clone();
    let open_workspace_local_config = local_config.clone();
    let open_workspace = move |e: Event<FormData>| {
        e.stop_propagation();
        let mut local_config = open_workspace_local_config.clone();

        let Some(selected) = open_workspace_selected.clone() else { return; };

        let Some(files) = e.files() else { return; };
        let files = files.files();
        let Some(workspace_dir) = files.get(0) else { return; };
        let workspace_dir = PathBuf::from(workspace_dir);


        spawn(async move {
            let Ok(_) = open_workspace_db(&workspace_dir).await else { return; };
            local_config.workspaces.insert(workspace_dir.clone());
            local_config.sign_in_state = Some(
                SignInState::ActiveWorkspace(user_id, selected, workspace_dir)
            );
            let _ = local_config.write(&LocalConfig::path());
        });        
    };

    let create_workspace = move |e: Event<MouseData>| {
        e.stop_propagation();
        show_create_workspace.set(has_selection);
    };    

    let local_config_sign_out = local_config.clone();
    let sign_out = move |e: Event<MouseData>| {
        e.stop_propagation();
        let mut local_config = local_config_sign_out.clone();
        spawn( async move { 
            let _ = common::client::signout::signout(&mut local_config).await;
        });
    };

    rsx! {
        div { class: "grid grid-cols-1 h-screen w-screen p-16 gap-4 place-content-center",
            servers::servers { local_config_resource, user_id },
            if has_selection {
                label { r#for: "open-workspace", class: "btn btn-neutral", "Open Workspace",
                    input { r#type: "file", onchange: open_workspace, directory: true, id: "open-workspace", hidden: true }
                }
            }
            button { onclick: create_workspace, class: "btn", disabled: (!has_selection).to_string(), "Create Workspace" }    
            button { onclick: sign_out, class: "btn btn-error", "Sign Out" }
        }, {
        if let Some(selected) = selected {
            rsx! { modal::modal {  
                show_modal: show_create_workspace,
                header: rsx ! { "Create Workspace" },
                body: rsx! { createworkspace::create_workspace {
                    local_config_resource,
                    selected,
                    user_id,
                } }
            }  }
        } else { 
            rsx! { }
        } }
    }   
}