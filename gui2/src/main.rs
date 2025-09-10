use common::localconfig::localconfig::{LocalConfig, SignInState};
use dioxus::desktop::{Config, WindowBuilder};
use dioxus::prelude::*;

use crate::localconfig::LocalConfigState;

mod components;

mod localconfig;
mod signin;
mod views;
mod workspacewatcher;

const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

fn main() {
    dioxus::LaunchBuilder::desktop()
        .with_cfg(Config::new().with_window(WindowBuilder::new().with_resizable(true)))
        .launch(app)
}

#[component]
fn app() -> Element {
    use_context_provider(|| LocalConfigState::new(LocalConfig::read(&LocalConfig::path()).unwrap()));
    let local_config_state = use_context::<LocalConfigState>();

    use_hook(|| {spawn( async move {
        let _ = localconfig::watch(local_config_state.local_config).await;
    })});

    rsx! {
        document::Stylesheet {
            href: TAILWIND_CSS
        }

        match &local_config_state.local_config.read().sign_in_state {
            Some(sign_in_state) => match sign_in_state {
                SignInState::SignedIn(user_id, selected) => {
                    views::home::home(views::home::homeProps { 
                        user_id: user_id.clone(),
                        last_workspace: None,
                        selected: selected.clone()
                    })
                },
                SignInState::ActiveWorkspace(user_id, url, dir) => {
                    views::workspace::workspace(views::workspace::workspaceProps { 
                        user_id: user_id.clone(),
                        url: url.clone(),
                        dir: dir.clone()
                    })
                },
            },
            None => signin::signin(),
        }
    }
}
