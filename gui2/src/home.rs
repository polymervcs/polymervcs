use std::path::PathBuf;
use url::Url;

use common::{db::user::UserId, localconfig::localconfig::LocalConfig};
use dioxus::prelude::*;

use crate::{components::{createworkspace, modal}, servers::{self}};

#[component]
pub fn home(user_id: UserId, last_workspace: Option<PathBuf>, selected: Option<Url>,) -> Element {
    let mut show_create_workspace = use_signal(|| false);
    let has_selection = selected.is_some();

    let open_workspace = move |e: Event<MouseData>| async move {
        e.stop_propagation();
    };

    let create_workspace = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        show_create_workspace.set(has_selection);
    };    

    let sign_out = move |e: Event<MouseData>| async move {
        e.stop_propagation();
        
        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let _ = common::client::signout::signout(&mut local_config).await;
    };

    rsx! {
        div { class: "grid grid-cols-1 h-screen w-screen p-16 gap-4 place-content-center",
            servers::servers { user_id },
            button { onclick: open_workspace, class: "btn btn-neutral", disabled: (!has_selection).to_string(), "Open Workspace" }
            button { onclick: create_workspace, class: "btn btn-neutral", disabled: (!has_selection).to_string(), "Create Workspace" }    
            button { onclick: sign_out, class: "btn btn-error", "Sign Out" }
        }, {
        if let Some(selected) = selected {
            rsx! { modal::modal {  
                show_modal: show_create_workspace,
                header: rsx ! { "Create Workspace" },
                body: rsx! { createworkspace::create_workspace {
                    selected,
                    user_id,
                } }
            }  }
        } else { 
            rsx! { }
        } }
    }   
}