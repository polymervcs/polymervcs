use common::{client::heartbeat::heartbeat, db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}, pvcserror::PVCSError};
use dioxus::{logger::tracing, prelude::*};
use url::Url;

use crate::components::modal;

#[derive(Debug)]
enum ComponentState {
    None,
    AddServer,
    AddingServer,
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

    let oninput_added_server_url = move |e: Event<FormData>| {
        e.prevent_default();
        added_server_url.set(e.value())
    };

    let local_config_onclick_add = local_config.clone();
    let onclick_add = move |e: Event<MouseData>| {
        e.prevent_default();
        component_state.set(ComponentState::AddingServer);
        let mut local_config = local_config_onclick_add.clone();
        async move {
            let server_url = match Url::parse(&*added_server_url.read()) {
                Ok(server_url) => server_url,
                Err(err) => {
                    component_state.set(ComponentState::Result(Err(err.into())));
                    return;
                }
            };

            if let Err(err) = heartbeat(&server_url).await {
                component_state.set(ComponentState::Result(Err(err.into())));
                return;
            }
                    
            let mut servers = local_config.servers.remove(&user_id).unwrap_or_default();
            servers.insert(server_url.clone());
            local_config.servers.insert(user_id, servers.clone());
            local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(server_url)));
            let _ = local_config.write(&LocalConfig::path());

            component_state.set(ComponentState::Result(Ok(())));
        }        
    };

    let local_config_onclick_remove = local_config.clone();
    let onclick_remove = move |e: Event<MouseData>| {
        e.prevent_default();
        let mut local_config = local_config_onclick_remove.clone();
        let Some(SignInState::SignedIn(_, Some(selected_server))) = local_config.sign_in_state else { return; };
        
        let Some(servers) = local_config.servers.get_mut(&user_id) else { return; };
        servers.remove(&selected_server);
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, None));
        let _ = local_config.write(&LocalConfig::path());
    };

    let show_modal = match &*component_state.read() {
        ComponentState::None => false,
        ComponentState::AddServer => true,
        ComponentState::AddingServer => true,
        ComponentState::Result(Ok(_)) => false,
        ComponentState::Result(Err(_)) => true,
    };

    rsx! {
        div { class: "flex w-full gap-1",
            select { class: "select grow", onchange: onchange_server,
                for server in local_config.get_servers(&user_id) {
                    option { "selected": is_server_selected(server, &selected), "{server}" }  
                }
            },
            button { onclick: move |_| { component_state.set(ComponentState::AddServer); }, class: "btn", "+" },
            button { onclick: onclick_remove, class: "btn", "-" },

            if show_modal {
                modal::modal {
                    onclose: move || { component_state.set(ComponentState::None); },
                    header: rsx! {
                        h3 { "Add Server" }
                    },
                    body: rsx! {
                        div { class: "overflow-visible relative flex flex-col w-full m-auto px-16 gap-4 place-content-center",
                            input { oninput: oninput_added_server_url, class: "input grow w-full", placeholder: "Server URL", value: "{added_server_url}" }
                            button { r#type: "submit", onclick: onclick_add, class: "btn w-full", "Add" },
                            if let ComponentState::AddingServer = &*component_state.read() {
                                div {
                                    class: "overflow-visible absolute flex overflow-x-auto items-center justify-center left-16 right-16 -bottom-12",
                                    span { class: "loading loading-xl loading-spinner text-primary" },
                                },                    
                            }
                            if let ComponentState::Result(Err(_)) = &*component_state.read() {
                                div {
                                    class: "overflow-visible absolute alert alert-error left-16 right-16 -bottom-16", role: "alert",
                                    span { "PVCS Server could not be reached. Please check the server URL." },
                                },                    
                            }
                        }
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