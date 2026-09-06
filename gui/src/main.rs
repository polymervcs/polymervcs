#![windows_subsystem = "windows"] //https://github.com/DioxusLabs/dioxus/issues/4878#issuecomment-3476417954
mod components;
mod hooks;
mod views;

mod localconfig;
mod tray;

use common::localconfig::localconfig::*;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::logger::tracing::Level;
use dioxus::prelude::*;

use crate::localconfig::use_local_config_provider;

const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

fn main() {
    dioxus::logger::init(Level::INFO).expect("failed to init logger");
    dioxus::LaunchBuilder::desktop()
        .with_cfg(Config::new()
            .with_window(WindowBuilder::new()
                .with_resizable(true)
                .with_min_inner_size(LogicalSize{ width: 1024, height: 768 })
                .with_title("PolymerVCS")
            )
            .with_menu(None)
        )
        .launch(app)
}

#[component]
fn app() -> Element {
    //crate::tray::init_tray();
    let local_config = use_local_config_provider()?;

    rsx! {
        document::Stylesheet { href: TAILWIND_CSS }

        SuspenseBoundary {
            fallback: |_| rsx! {
                div { class: "flex h-screen w-screen",
                    div { class: "flex flex-row f-full m-auto gap-2",
                        "Loading..."
                        span { class: "loading loading-xs loading-spinner text-primary" }
                    }
                },
            },
            match local_config.gui_state().transpose() {
                GuiStateStoreTransposed::SignedOut => rsx! { views::signin::signin {} },
                GuiStateStoreTransposed::SignedIn(signed_in) => {
                    let server_url = signed_in.server_url().cloned();
                    let login_session = match local_config.sessions().read().get(&server_url) {
                        Some(login_session) => login_session.clone(),
                        None => return rsx! { views::signin::signin {} },
                    };
                    match signed_in.gui_view().transpose() {
                        GuiViewStateStoreTransposed::Home => rsx! {
                            views::home::home {
                                server_url,
                                login_session,
                            }
                        },
                        GuiViewStateStoreTransposed::Workspace(workspace_view) => rsx! {
                            views::workspace::workspace {
                                server_url,
                                login_session,
                                workspace_view,
                            }
                        },
                    }
                },
            }
        }
    }
}
