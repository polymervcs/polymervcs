#![windows_subsystem = "windows"] //https://github.com/DioxusLabs/dioxus/issues/4878#issuecomment-3476417954
mod components;
mod views;

mod localconfig;
#[allow(dead_code)] // init_tray() is disabled in app() until Dioxus tray menu events work again
mod tray;

use common::localconfig::localconfig::*;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::logger::tracing::Level;
use dioxus::prelude::*;

use crate::localconfig::use_local_config_provider;

const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");
const ALLO_FONT: Asset = asset!("/assets/allo-font", AssetOptions::folder());

// TODO: Support light & dark themes
const BACKGROUND_COLOR: (u8, u8, u8, u8) = (29, 35, 42, 255);

fn main() {
    common::install_crypto_provider();
    dioxus::logger::init(Level::INFO).expect("failed to init logger");
    // GTK uses the program name as the Wayland app id (and X11 WM_CLASS), which desktops match against
    // .desktop file names to find the window's icon. Must match packaging/linux/pvcsgui.desktop, and the
    // pvcsgui.desktop that `dx bundle` names after the binary.
    #[cfg(target_os = "linux")]
    glib::set_prgname(Some("pvcsgui"));
    let config = Config::new()
        .with_window(WindowBuilder::new()
            .with_resizable(true)
            .with_min_inner_size(LogicalSize{ width: 1024, height: 768 })
            .with_title("PolymerVCS")
            .with_background_color(BACKGROUND_COLOR)
        )
        .with_background_color(BACKGROUND_COLOR)
        .with_custom_head(format!(r#"<link rel="stylesheet" href="{ALLO_FONT}/allo.css"><link rel="stylesheet" href="{TAILWIND_CSS}">"#));
    // macOS keeps the default menu bar, since its menus are what give the app Cmd+Q and the cut, copy and paste keys.
    #[cfg(not(target_os = "macos"))]
    let config = config.with_menu(None);
    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(app)
}

#[component]
fn app() -> Element {
    //crate::tray::init_tray();
    let local_config = use_local_config_provider()?;

    rsx! {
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
                    let server_url = signed_in.server_url();
                    let login_session = local_config.sessions().read().get(&*server_url.read()).cloned();
                    match (login_session, signed_in.gui_view().transpose()) {
                        (None, _) => rsx! { views::signin::signin {} },
                        (Some(login_session), GuiViewStateStoreTransposed::Home) => rsx! {
                            views::home::home {
                                server_url,
                                login_session,
                            }
                        },
                        (Some(login_session), GuiViewStateStoreTransposed::Workspace(workspace_view)) => rsx! {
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
