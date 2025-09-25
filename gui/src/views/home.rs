use std::path::PathBuf;
use url::Url;

use common::{client::signout::signout, db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace_db, pvcserror::PVCSError};
use dioxus::{logger::tracing, prelude::*};

use crate::{components::{createworkspace, modal, servers}};

#[derive(Debug)]
enum ComponentState {
    None,
    Opening,
    Creating(Url),
    #[allow(dead_code)]
    Result(Option<PVCSError>),
}

#[component]
pub fn home(
    local_config: LocalConfig,
    user_id: UserId,
    selected: Option<Url>
) -> Element {
    let mut component_state = use_signal(|| ComponentState::None);

    let open_workspace_selected = selected.clone();
    let open_workspace_local_config = local_config.clone();
    let open_workspace = move |e: Event<FormData>| {
        e.stop_propagation();
        component_state.set(ComponentState::Opening);
        let mut local_config = open_workspace_local_config.clone();
        let Some(selected) = open_workspace_selected.clone() else { return; };

        let Some(files) = e.files() else { return; };
        let files = files.files();
        let Some(workspace_dir) = files.get(0) else { return; };
        let workspace_dir = PathBuf::from(workspace_dir);

        spawn(async move {
            if let Err(err) = open_workspace_db(&workspace_dir) { 
                component_state.set(ComponentState::Result(Some(err)));
                return;
            };

            local_config.workspaces.insert(workspace_dir.clone());
            local_config.sign_in_state = Some(
                SignInState::ActiveWorkspace(user_id, selected, workspace_dir)
            );
            let _ = local_config.write(&LocalConfig::path());

            component_state.set(ComponentState::Result(None));
        });        
    };
    let onclick_create_workspace_selected = selected.clone();
    let onclick_create_workspace = move |e: Event<MouseData>| {
        e.stop_propagation();
        if let Some(selected) = &onclick_create_workspace_selected {
            component_state.set(ComponentState::Creating(selected.clone()));
        }
    };    

    let onclick_sign_out_local_config = local_config.clone();
    let onclick_sign_out = move |e: Event<MouseData>| {
        e.stop_propagation();
        let mut local_config = onclick_sign_out_local_config.clone();
        async move { 
            let _ = signout(&mut local_config).await;
        }
    };

    let on_create_workspace_local_config = local_config.clone();
    let on_create_workspace = move |(selected, dir, name)| {
        let mut local_config = on_create_workspace_local_config.clone();
        
        async move {
            use common::client::createworkspace::create_workspace;
            tracing::debug!("Creating Workspace");
            let dir = PathBuf::from(dir);

            let token = match local_config.get_active_session_access_token() {
                Ok(token) => token,
                Err(err) => {
                    tracing::debug!("create_workspace() error: {:?}", err);
                    component_state.set(ComponentState::Result(Some(err)));
                    return;
                },
            };

            if let Err(err) = create_workspace(&token, &selected, &user_id, &name, &dir,).await {   
                tracing::debug!("create_workspace() error: {:?}", err);
                component_state.set(ComponentState::Result(Some(err)));
                return;
            };

            let dir = dir.join(name);
            local_config.workspaces.insert(dir.clone());
            local_config.sign_in_state = Some(SignInState::ActiveWorkspace(user_id, selected, dir));
            let _ = local_config.write(&LocalConfig::path());

            component_state.set(ComponentState::Result(None));
        }
    };

    rsx! {
        div { class: "grid grid-cols-1 h-screen w-screen p-16 gap-4 place-content-center",
            servers::servers {
                local_config: local_config.clone(),
                user_id,
                selected: selected.clone() 
            },
            if selected.is_some() {
                label { r#for: "open-workspace", class: "btn btn-neutral", "Open Workspace",
                    input { r#type: "file", onchange: open_workspace, directory: true, id: "open-workspace", hidden: true }
                }
            }
            button { onclick: onclick_create_workspace, class: "btn", disabled: (!selected.is_some()).to_string(), "Create Workspace" }    
            button { onclick: onclick_sign_out, class: "btn btn-error", "Sign Out" }
        },
        if let ComponentState::Creating(selected) = &*component_state.read() {
            modal::modal {
                onclose: move || { component_state.set(ComponentState::None); },
                header: rsx ! { "Create Workspace" },
                body: rsx! {
                    createworkspace::create_workspace {
                        selected: selected.clone(),
                        user_id,
                        on_create_workspace,
                    }
                }
            }
        }
    }   
}