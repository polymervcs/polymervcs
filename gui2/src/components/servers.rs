use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}};
use dioxus::{logger::tracing, prelude::*};
use url::Url;

use crate::{components::modal, localconfig::LocalConfigState};

#[component]
pub fn servers(user_id: UserId) -> Element {
    let local_config = use_context::<LocalConfigState>().local_config;
    
    let mut show_add_server = use_signal(|| false);
    let mut added_server_url = use_signal(|| String::new());
    
    let mut selected_server_url = use_signal(|| String::new());
    use_effect(move|| {
        let local_config = local_config();
        let servers = local_config.get_servers(&user_id);
        selected_server_url.set(servers.first().cloned().unwrap_or(String::new()));
    });

    let onchange_server = move |e: Event<FormData>| async move {
        let value = e.data.value();
        tracing::info!("onchange_server: {value}");
        selected_server_url.set(value);
    };

    let on_added_server_url = move |e: Event<FormData>| async move {
        added_server_url.set(e.value())
    };

    let onclick_add = move |e: Event<MouseData>| async move {
        e.prevent_default();
        tracing::info!("onclick_add");

        let str = added_server_url.read();
        tracing::info!("Trying to add server: {str}");        
        
        let Ok(server_url) = Url::parse(&str) else {
            return;
        };
        
        // https://pvcscloud.com/andoowhy/testing123
        
        tracing::info!("Adding server: {server_url}");        
        show_add_server.set(false);
        selected_server_url.set(server_url.to_string());
        
        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let mut servers = config.servers.remove(&user_id).unwrap_or_default();
        servers.insert(server_url.clone());
        config.servers.insert(user_id, servers.clone());
        config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(server_url)));
        let _ = config.write(&LocalConfig::path());

    };

    let onclick_remove = move |e: Event<MouseData>| async move {
        e.prevent_default();
        tracing::info!("onclick_remove");

        let Ok(selected_server) = Url::parse(&selected_server_url.read()) else {
            return;
        };
        
        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let mut servers = config.servers.remove(&user_id).unwrap_or_default();
        servers.remove(&selected_server);
        config.servers.insert(user_id, servers.clone());
        config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(selected_server)));
        let _ = config.write(&LocalConfig::path());
    };   

    rsx! {
        div { class: "flex w-full gap-1",
            select { class: "select grow", onchange: onchange_server,
                for server in local_config.read().get_servers(&user_id) {
                    if server == **selected_server_url.read() {
                        option { "selected": true,
                            "{server}" 
                        }
                    } else {
                        option { "{server}" }
                    }   

                }
            }
            button { onclick: move |_| { show_add_server.set(true) }, class: "btn btn-neutral", "+" }
            button { onclick: onclick_remove, class: "btn btn-neutral", "-" }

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