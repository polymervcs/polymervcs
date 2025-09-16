use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}};
use dioxus::{logger::tracing, prelude::*};
use url::Url;

use crate::components::modal;

#[component]
pub fn servers(
    local_config_resource: Resource<LocalConfig>,
    user_id: UserId,
) -> Element {
    let Some(local_config) = local_config_resource.cloned() else { return rsx!{ }; };   
    let Some(sign_in_state) = local_config.sign_in_state.clone() else {return rsx! { } }; 

    let mut show_add_server = use_signal(|| false);
    let mut added_server_url = use_signal(|| String::new());

    let local_config_onchange_server = local_config.clone();
    let onchange_server = move |e: Event<FormData>| {
        e.prevent_default();
        let mut local_config  = local_config_onchange_server.clone();
        let value = e.data.value();
        tracing::info!("onchange_server: {value}");
        
        let Ok(url) = Url::parse(&value) else { return; } ;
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
        tracing::info!("onclick_add");

        let str = added_server_url.read();
        tracing::info!("Trying to add server: {str}");        
        
        let Ok(server_url) = Url::parse(&str) else { return; };
        
        // https://pvcscloud.com/andoowhy/testing123
        
        tracing::info!("Adding server: {server_url}");        
        show_add_server.set(false);
        
        let mut servers = local_config.servers.remove(&user_id).unwrap_or_default();
        servers.insert(server_url.clone());
        local_config.servers.insert(user_id, servers.clone());
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(server_url)));
        let _ = local_config.write(&LocalConfig::path());
    };

    let local_config_onclick_remove = local_config.clone();
    let onclick_remove = move |e: Event<MouseData>| {
        e.prevent_default();
        let mut local_config = local_config_onclick_remove.clone();
        tracing::info!("onclick_remove");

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
                    option { "selected": is_server_selected(server, &sign_in_state), "{server}" }  
                }
            }
            button { onclick: move |_| { show_add_server.set(true) }, class: "btn", "+" }
            button { onclick: onclick_remove, class: "btn", "-" }

            modal::modal {
                show_modal: show_add_server,
                header: rsx! {
                    h3 { "Add Server" }
                },
                body: rsx! {
                    input { oninput: on_added_server_url, class: "input grow", placeholder: "Server URL", value: "{added_server_url}" }
                    button { r#type: "submit", onclick: onclick_add, class: "btn", "Add" }
                }
            }
        }
    }
}

fn is_server_selected(server: String, sign_in_state: &SignInState) -> bool {
    let SignInState::SignedIn(_, Some(selected_server)) = sign_in_state else { return false; };
    server == selected_server.to_string()
}