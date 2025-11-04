#![windows_subsystem = "windows"] //https://github.com/DioxusLabs/dioxus/issues/4878#issuecomment-3476417954
use common::localconfig::localconfig::{LocalConfig, SignInState};
use common::pvcserror::PVCSError;
use dioxus::desktop::muda::MenuItem;
use dioxus::desktop::tao::platform::windows::WindowBuilderExtWindows;
use dioxus::desktop::trayicon::{default_tray_icon, init_tray_icon, DioxusTrayMenu};
use dioxus::desktop::{use_tray_menu_event_handler, Config, WindowBuilder};
use dioxus::{logger::tracing, prelude::*};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::channel;
use url::Url;

use crate::tray::init_tray;

mod components;
mod tray;
mod views;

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
    //init_tray();

    let local_config_resource = use_resource(move || async move {
        LocalConfig::read(&LocalConfig::path()).unwrap()
    });
    spawn(async move {
        let _ = watch_local_config(local_config_resource).await;
    });
    
    let local_config = local_config_resource.suspend()?.cloned();    

    rsx! {
        document::Stylesheet {
            href: TAILWIND_CSS
        }

        SuspenseBoundary {  
            fallback: |_| rsx! {
                div { class: "flex h-screen w-screen",
                    div { class: "flex flex-row f-full m-auto gap-2",
                        "Loading...",
                        span { class: "loading loading-xs loading-spinner text-primary" },
                    },
                },
            },
            match &local_config.sign_in_state {
                Some(sign_in_state) => match sign_in_state {
                    SignInState::SignedIn(user_id, selected) => rsx! {
                        views::home::home { 
                            local_config: local_config.clone(),
                            user_id: user_id.clone(),
                            selected: selected.clone(),
                        }
                    },
                    SignInState::ActiveWorkspace(user_id, url, dir) => rsx! { 
                        views::workspace::workspace {
                            local_config: local_config.clone(),
                            user_id: user_id.clone(),
                            url: url.clone(),
                            dir: dir.clone(),
                        }
                    },
                },
                None => rsx! {
                    views::signin::signin {
                        local_config_resource
                    }
                },
            }
        }
    }
}


async fn watch_local_config(mut local_config_resource: Resource<LocalConfig>) -> Result<(), PVCSError> {
    let (tx, mut rx) = channel(1);

    let mut watcher = RecommendedWatcher::new(
        move |ev: notify::Result<Event>| {
            let Ok(ev) = ev else { return; };
            let EventKind::Modify(_modify) = ev.kind else { return; };
            tx.blocking_send(()).unwrap(); 
        },
        notify::Config::default(),
    )?;
    
    watcher.watch(&LocalConfig::path(), RecursiveMode::NonRecursive)?;

    while rx.recv().await.is_some() {
        tracing::debug!("Local Config Modified, re-reading");
        local_config_resource.restart();
    } 

    Ok(())
}
