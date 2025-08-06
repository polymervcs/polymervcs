use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}};
use dioxus::{logger::tracing, prelude::*};
use url::Url;

use crate::{components::modal, localconfig::LocalConfigState};
use crate::components;
use crate::components::modal::ModalProps;

#[component]
pub fn servers(user_id: UserId) -> Element {
    let local_config = use_context::<LocalConfigState>().local_config;

    let mut show_modal = use_signal(|| false);
    let mut server_url = use_signal(|| String::new());

    let on_server_url = move |e: Event<FormData>| async move {
        server_url.set(e.value())
    };

    let add = move |e: Event<MouseData>| async move {
        e.stop_propagation();

        let str = server_url.read();

        show_modal.set(false);

        tracing::info!("Trying to add server: {str}");        

        let Ok(server_url) = Url::parse(&server_url.read()) else {
            return;
        };

        // https://pvcscloud.com/andoowhy/testing123

        tracing::info!("Adding server: {server_url}");        
        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let mut servers = config.servers.remove(&user_id).unwrap_or_default();
        servers.insert(server_url.clone());
        config.servers.insert(user_id, servers.clone());
        config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(server_url)));
        let _ = config.write(&LocalConfig::path());

    };

    let remove = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        
    };   

    rsx! {
        div { class: "flex", class: "w-full", class: "gap-1",
            select { class: "select", class: "grow", value: "inactive",
                for server in local_config.read().get_servers(&user_id) {
                    option { "{server}" }
                }
            }
            label { class: "btn", r#for: "add_server_modal", "+" }
            button { onclick: remove, class: "btn", "-" }

           modal::modal { 
                on_show_modal: move |_| {
                    let old = *show_modal.read();
                    show_modal.set(!old);
                },
                show_modal,
                header: rsx! {
                    h3 { "Add Server" }
                },
                children: rsx! {
                    input { oninput: on_server_url, class: "input", class: "grow", placeholder: "Server URL", value: "{server_url}" }
                    button { r#type: "submit", onclick: add, class: "btn", "Add" }
                }
            }
        }
    }
}