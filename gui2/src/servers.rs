use common::db::user::UserId;
use dioxus::prelude::*;

use crate::localconfig::LocalConfigState;

#[component]
pub fn servers(user_id: UserId) -> Element {
    let local_config = use_context::<LocalConfigState>().local_config;    

    let add = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        
    };

    let remove = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        
    };

    rsx! {
        div { class: "flex", class: "w-full", class: "gap-1",
            select { class: "select", class: "grow",
                for server in local_config.read().get_servers(&user_id) {
                    option { "{server}" }
                }
            },
            button { onclick: add, class: "btn", "+" },
            button { onclick: remove, class: "btn", "-" }
        }
    }
}