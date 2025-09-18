use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}, pvcserror::PVCSError};
use dioxus::prelude::*;
use url::Url;

use crate::components::modal;

#[derive(Debug)]
enum ComponentState {
    None,
    Adding,
    Result(Result<(), PVCSError>),
}

#[component]
pub fn servers(
    local_config_resource: Resource<LocalConfig>,
    user_id: UserId,
    selected: Option<Url>,
) -> Element {
    let local_config = local_config_resource
        .suspend()?
        .cloned();
    
    let mut component_state = use_signal(|| ComponentState::None);

    let mut added_server_url = use_signal(|| String::new());

    let local_config_onchange_server = local_config.clone();
    let onchange_server = move |e: Event<FormData>| {
        e.prevent_default();
        let mut local_config  = local_config_onchange_server.clone();
        let value = e.data.value();        
        let Ok(url) = Url::parse(&value) else { return; };
        
        if !local_config.has_server(&user_id, &url) { return; };

        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(url)));
        let _ = local_config.write(&LocalConfig::path());
    };

    let on_added_server_url = move |e: Event<FormData>| {
        e.prevent_default();
        added_server_url.set(e.value())
    };

    let local_config_onclick_add = local_config.clone();
    let onclick_add = move |e: Event<MouseData>| {
        e.prevent_default();
        let mut local_config = local_config_onclick_add.clone();
        let str = added_server_url.read();
        
        let server_url = match Url::parse(&str) {
            Ok(server_url) => server_url,
            Err(err) => {
                component_state.set(ComponentState::Result(Err(err.into())));
                return;
            }
        };
                
        let mut servers = local_config.servers.remove(&user_id).unwrap_or_default();
        servers.insert(server_url.clone());
        local_config.servers.insert(user_id, servers.clone());
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(server_url)));
        let _ = local_config.write(&LocalConfig::path());

        component_state.set(ComponentState::Result(Ok(())));
    };

    let local_config_onclick_remove = local_config.clone();
    let onclick_remove = move |e: Event<MouseData>| {
        e.prevent_default();
        let mut local_config = local_config_onclick_remove.clone();
        let Some(SignInState::SignedIn(_, Some(selected_server))) = local_config.sign_in_state else { return; };
        
        let mut servers = local_config.servers.remove(&user_id).unwrap_or_default();
        servers.remove(&selected_server);
        local_config.servers.insert(user_id, servers.clone());
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(selected_server)));
        let _ = local_config.write(&LocalConfig::path());
    };   

    rsx! {
        div { class: "flex w-full gap-1",
            select { class: "select grow", onchange: onchange_server,
                for server in local_config.get_servers(&user_id) {
                    option { "selected": is_server_selected(server, &selected), "{server}" }  
                }
            },
            button { onclick: move |_| { component_state.set(ComponentState::Adding); }, class: "btn", "+" },
            button { onclick: onclick_remove, class: "btn", "-" },

            if let ComponentState::Adding = &*component_state.read() {
                modal::modal {
                    onclose: move || { component_state.set(ComponentState::None); },
                    header: rsx! {
                        h3 { "Add Server" }
                    },
                    body: rsx! {
                        input { oninput: on_added_server_url, class: "input grow", placeholder: "Server URL", value: "{added_server_url}" }
                        button { r#type: "submit", onclick: onclick_add, class: "btn", "Add" }
                    }
                },
            }
        }
    }
}

fn is_server_selected(server: String, selected: &Option<Url>) -> bool {
    let Some(selected) = selected else { return false; };
    server == selected.to_string()
}