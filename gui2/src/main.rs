use common::localconfig::localconfig::{self, LocalConfig, SignInState};
use common::pvcserror::PVCSError;
use dioxus::desktop::{Config, WindowBuilder};
use dioxus::{logger::tracing, prelude::*};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::channel;

mod components;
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
    let local_config_resource = use_resource(move || async move {
        LocalConfig::read(&LocalConfig::path()).unwrap()
    });

    spawn(async move {
        let _ = watch_local_config(local_config_resource).await;
    });    

    use_context_provider(|| local_config_resource);
    let Some(local_config) = use_context::<Resource<LocalConfig>>()() else {return rsx! { } };

    rsx! {
        document::Stylesheet {
            href: TAILWIND_CSS
        }

        match local_config.sign_in_state {
            Some(sign_in_state) => match sign_in_state {
                SignInState::SignedIn(user_id, selected) => {
                    views::home::home(views::home::homeProps { 
                        user_id: user_id.clone(),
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

async fn watch_local_config(mut local_config_resource: Resource<LocalConfig>) -> Result<(), PVCSError> {
    let (tx, mut rx) = channel(1);

    let mut watcher = RecommendedWatcher::new(
        move |ev: notify::Result<Event>| {
            if let Ok(ev) = ev {
                if ev.kind.is_modify() {
                    tx.blocking_send(()).unwrap();
                }
            }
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