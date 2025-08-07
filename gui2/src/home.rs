use std::path::PathBuf;
use url::Url;

use common::{db::user::UserId, localconfig::localconfig::LocalConfig};
use dioxus::prelude::*;

use crate::servers::{self};

#[component]
pub fn home(user_id: UserId, last_workspace: Option<PathBuf>, selected: Option<Url>,) -> Element {
    let open_workspace = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        
    };

    let create_workspace = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        
    };

    let sign_out = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        
        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let _ = common::client::signout::signout(&mut local_config).await;
    };

    rsx! {
        div { class: "grid grid-cols-1 h-screen w-screen p-16 gap-4 place-content-center",
            servers::servers { user_id },
            button { onclick: open_workspace, disabled: true, class: "btn", "Open Workspace" }
            button { onclick: create_workspace, disabled: true, class: "btn", "Create Workspace" }    
            button { onclick: sign_out, class: "btn", class: "btn-error", "Sign Out" }
        }
    }   
}