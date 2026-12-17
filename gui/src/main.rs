#![windows_subsystem = "windows"] //https://github.com/DioxusLabs/dioxus/issues/4878#issuecomment-3476417954
mod components;
mod views;

mod localconfig;
mod logs;
#[allow(dead_code)] // init_tray() is disabled in app() until Dioxus tray menu events work again
mod tray;

use common::{client::sessionstore::{KeyringLocked, load_session, subscribe_keyring_locked}, localconfig::localconfig::*};
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use tracing::Level;
use dioxus::prelude::*;

use crate::{components::modals::modal::Modal, localconfig::use_local_config_provider};

const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");
const ALLO_FONT: Asset = asset!("/assets/allo-font", AssetOptions::folder());

// TODO: Support light & dark themes
const BACKGROUND_COLOR: (u8, u8, u8, u8) = (29, 35, 42, 255);

fn main() {
    common::install_crypto_provider();
    // Before launch, which would otherwise set up its own logger
    #[expect(clippy::expect_used, reason = "it only fails when a logger is already set, and nothing has set one yet")]
    logs::init(Level::INFO).expect("failed to init logger");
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

/// Bumped whenever this window saves a session. The keyring can't be watched, so this is how the signed in view
/// learns a session it found missing is there now.
#[derive(Clone, Copy)]
pub struct SessionsVersion(pub Signal<u64>);

#[component]
fn app() -> Element {
    //crate::tray::init_tray();
    let local_config = use_local_config_provider()?;
    let mut sessions_version = use_context_provider(|| SessionsVersion(Signal::new(0))).0;

    // Calls that find the keyring locked fail all over the GUI, so they're listened for here, to ask for it to be unlocked.
    let mut keyring_locked = use_signal(|| false);
    use_future(move || async move {
        let mut locked = subscribe_keyring_locked();
        while locked.changed().await.is_ok() {
            keyring_locked.set(true);
        }
    });
    // Once unlocked, the session it couldn't be read from before is read again
    let mut try_again = move || {
        keyring_locked.set(false);
        *sessions_version.write() += 1;
    };

    // Only the server signed in to, so moving between views doesn't read the keyring again
    let signed_in_server_url = use_memo(move || match &*local_config.gui_state().read() {
        GuiState::SignedIn(signed_in) => Some(signed_in.server_url.clone()),
        GuiState::SignedOut => None,
    });
    // Paired with the server it was loaded for, so a session isn't shown for another server while it reloads
    let loaded_session = use_resource(move || {
        let _ = sessions_version();
        let server_url = signed_in_server_url();
        async move {
            let server_url = server_url?;
            let session = load_session(&server_url).await.unwrap_or_else(|err| {
                error!("{err:#}");
                None
            });
            Some((server_url, session))
        }
    });

    rsx! {
        SuspenseBoundary {
            fallback: |_| rsx! { Loading {} },
            match local_config.gui_state().transpose() {
                GuiStateStoreTransposed::SignedOut => rsx! { views::signin::signin {} },
                GuiStateStoreTransposed::SignedIn(signed_in) => {
                    let server_url = signed_in.server_url();
                    match &*loaded_session.read() {
                        Some(Some((loaded_server_url, login_session))) if *loaded_server_url == *server_url.read() => {
                            match (login_session.clone(), signed_in.gui_view().transpose()) {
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
                        _ => rsx! { Loading {} },
                    }
                },
            }
        }
        if keyring_locked() {
            Modal {
                onclose: move || try_again(),
                header: rsx! { "Keyring Locked" },
                body: rsx! {
                    div { class: "flex flex-col gap-4",
                        p { "{KeyringLocked}" }
                        button {
                            class: "btn btn-primary self-end",
                            r#type: "button",
                            onclick: move |_| try_again(),
                            "Try Again"
                        }
                    }
                },
            }
        }
    }
}

#[component]
fn Loading() -> Element {
    rsx! {
        div { class: "flex h-screen w-screen",
            div { class: "flex flex-row f-full m-auto gap-2",
                "Loading..."
                span { class: "loading loading-xs loading-spinner text-primary" }
            }
        }
    }
}
