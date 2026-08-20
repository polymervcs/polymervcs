#![windows_subsystem = "windows"] //https://github.com/DioxusLabs/dioxus/issues/4878#issuecomment-3476417954
mod components;
mod hooks;
mod views;

mod localconfig;
mod tray;


use common::localconfig::localconfig::SignInState;
use dioxus::desktop::{Config, WindowBuilder};
use dioxus::prelude::*;

use crate::localconfig::LocalConfigSignal;

const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

fn main() {
    dioxus::LaunchBuilder::desktop()
        .with_cfg(Config::new()
            .with_window(WindowBuilder::new()
                .with_resizable(true)
                .with_title("PolymerVCS")
            )
            .with_menu(None)
        )
        .launch(app)
}

#[component]
fn app() -> Element {
    //crate::tray::init_tray();
    let local_config = LocalConfigSignal::use_context_provider()?;

    rsx! {
        document::Stylesheet { href: TAILWIND_CSS }

        SuspenseBoundary {
            fallback: |_| rsx! {
                div { class: "flex h-screen w-screen",
                    div { class: "flex flex-row f-full m-auto gap-2",
                        "Loading..."
                        span { class: "loading loading-xs loading-spinner text-primary" }
                    }
                }
            },
            match &local_config.read().sign_in_state {
                Some(sign_in_state) => {
                    match sign_in_state {
                        SignInState::SignedIn(user_id, server_url) => rsx! {
                            views::home::home {
                                user_id: user_id.clone(),
                                server_url: server_url.clone(),
                            }
                        },
                        SignInState::ActiveWorkspace(user_id, url, dir) => rsx! {
                            views::workspace::workspace {
                                user_id: user_id.clone(),
                                server_url: url.clone(),
                                workspace_dir: dir.clone(),
                            }
                        },
                    }
                }
                None => rsx! {
                    views::signin::signin {}
                },
            }
        }
    }
}