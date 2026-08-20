use common::{client::heartbeat::heartbeat, db::user::UserId, localconfig::localconfig::SignInState, pvcserror::PVCSError};
use dioxus::prelude::*;
use url::Url;

use crate::{components::modal, localconfig::use_local_config};

#[derive(Debug)]
enum ComponentState {
    None,
    AddServer,
    AddingServer,
    Result(Result<(), PVCSError>),
}

#[component]
pub fn servers(
    user_id: UserId,
    selected: Option<Url>,
) -> Element {
    let mut local_config = use_local_config();
    let mut component_state = use_signal(|| ComponentState::None);

    let mut added_server_url = use_signal(|| String::new());

    let onchange_server = move |e: Event<FormData>| {
        e.prevent_default();
        let value = e.data.value();
        let Ok(url) = Url::parse(&value) else { return; };

        if !local_config.read().has_server(&user_id, &url) { return; };

        local_config.write().sign_in_state = Some(SignInState::SignedIn(user_id, Some(url)));
    };

    let oninput_added_server_url = move |e: Event<FormData>| {
        e.prevent_default();
        added_server_url.set(e.value())
    };

    let onclick_add = move |e: Event<MouseData>| {
        e.prevent_default();
        component_state.set(ComponentState::AddingServer);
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

            let mut config = local_config.write();
            let mut servers = config.servers.remove(&user_id).unwrap_or_default();
            servers.insert(server_url.clone());
            config.servers.insert(user_id, servers);
            config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(server_url)));

            component_state.set(ComponentState::Result(Ok(())));
        }
    };

    let onclick_remove = move |e: Event<MouseData>| {
        e.prevent_default();
        let mut config = local_config.write();
        let Some(SignInState::SignedIn(_, Some(selected_server))) = config.sign_in_state.clone() else { return; };

        let Some(servers) = config.servers.get_mut(&user_id) else { return; };
        servers.remove(&selected_server);
        config.sign_in_state = Some(SignInState::SignedIn(user_id, None));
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
                for server in local_config.read().get_servers(&user_id) {
                    option { "selected": is_server_selected(server, &selected), "{server}" }  
                }
            },
            button { onclick: move |_| { component_state.set(ComponentState::AddServer); }, class: "btn", "+" },
            button { onclick: onclick_remove, class: "btn", "-" },

            if show_modal {
                modal::modal {
                    onclose: move || { component_state.set(ComponentState::None); },
                    header: rsx! { "Add Server" },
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