
use common::localconfig::localconfig::{LocalConfig, SignInState};
use common::{get_workspace, open_workspace_db};
use common::pvcserror::PVCSError;
use dioxus::desktop::{Config, WindowBuilder};
use dioxus::html::div;
use dioxus::{logger::tracing, prelude::*};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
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

    let workspace_resource= use_resource(move || async move {
        tracing::debug!("workspace_resource running");
        let Some(local_config) = local_config_resource() else { return None; };
        let Some(sign_in_state) = local_config.sign_in_state else { return None; };
        let SignInState::ActiveWorkspace(_, _, workspace_dir) = sign_in_state else { return None; };

        let workspace_db = open_workspace_db(&workspace_dir).await.unwrap();

        tracing::debug!("workspace_resource finished with some workspace");
        Some(get_workspace(&workspace_db).unwrap()) 
    });
    
    let Some(local_config) = local_config_resource.cloned() else { return rsx!{ }; };    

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
                        workspace_resource,
                        user_id,
                        url,
                        dir,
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
