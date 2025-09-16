use std::path::PathBuf;

use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}, workspace::{op::{addfile::add_file, changefile::change_file, deletefile::delete_file, renamefile::rename_file}, workspace::Workspace}, workspace_relative_path, PVCS_ROOT_DIR};
use dioxus::{logger::tracing, prelude::*};

use notify::{event::{ModifyKind, RenameMode}, Config, EventKind, RecommendedWatcher, RecursiveMode, Result, Watcher};
use path_slash::PathBufExt;
use tokio::sync::mpsc::channel;
use url::Url;


use crate::components::{branches, commits, pendingchanges};

#[component]
pub fn workspace(
    local_config_resource: Resource<LocalConfig>,
    workspace_resource: Resource<Option<Workspace>>,
    user_id: UserId,
    url: Url,
    dir: PathBuf
) -> Element {
    let Some(mut local_config) = local_config_resource() else {return rsx! { } };

    let workspace_dir = dir.clone();
    spawn(async move {       
        let (tx, mut rx) = channel(16);

        let workspace_dir_watcher = dir.clone();
        let mut watcher = RecommendedWatcher::new(
            move |ev: Result<notify::Event>| {
                
                let tx = tx.clone();
                let Ok(ev) = ev else { return; };
                
                // Ignore any changes in PVCS_ROOT_DIR
                for path in &ev.paths {                
                    if workspace_relative_path(&workspace_dir_watcher, path).starts_with(PVCS_ROOT_DIR) {
                        return;
                    }
                }
                
                match ev.kind {
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) => tx.blocking_send(ev).unwrap(),
                    _ => (),
                }
            },
            Config::default(),
        ).unwrap();
        
        watcher.watch(&dir, RecursiveMode::Recursive).unwrap();
        // watcher should stop watching on drop
        
        let mut in_progress_rename = None;
        while let Some(ev) = rx.recv().await {
            for file_path in ev.paths {
                handle_file(&dir, file_path, ev.kind, &mut in_progress_rename, workspace_resource).await;
            }
        }
        
    });

    let on_click_home_url = url.clone();
    let on_click_home = move |e: Event<MouseData>| {
        e.prevent_default();
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(on_click_home_url.clone())));
        let _ = local_config.write(&LocalConfig::path());
        local_config_resource.restart();
    };

    rsx! {
        div { class: "tabs tabs-border",
            input { r#type: "radio", onclick: on_click_home, name: "workspace", class: "tab", aria_label: "Home" },
            // input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Home" },
            div { class: "tab-content p-1", },

            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Pending Changes", checked: true },
            div { class: "tab-content p-1",
                pendingchanges::pending_changes {
                    local_config_resource,
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                }
            },

            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Branches" },
            div { class: "tab-content", 
                branches::branches { 
                    local_config_resource,
                    workspace_resource,
                    workspace_dir: workspace_dir.clone(),
                }
            },

            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Commits" },
            div { class: "tab-content", 
                commits::commits {  }
            },
        }
    }
}

#[inline(always)]
async fn handle_file(
    workspace_dir: &PathBuf,
    file_path: PathBuf,
    kind: EventKind,
    mut in_progress_rename: &mut Option<String>,
    mut workspace_resource: Resource<Option<Workspace>>,
) {
    let relative_path = String::from(file_path.to_slash_lossy());
    match kind {
        EventKind::Any => { },
        EventKind::Access(_) => { },
        EventKind::Create(_) => {
            let _ = add_file(workspace_dir, &file_path, relative_path).await;
            workspace_resource.restart();
        },
        EventKind::Modify(modify_kind) => {
            tracing::debug!("path: {:?} | modify kind: {:?}", file_path, modify_kind);
            match modify_kind {
                ModifyKind::Any => {
                    let _ = change_file(&workspace_dir, &file_path).await;
                    workspace_resource.restart();
                },
                ModifyKind::Name(rename_mode) => match rename_mode {
                    RenameMode::From => {
                        assert!(in_progress_rename.is_none());
                        #[allow(unused_assignments)]
                        {
                            in_progress_rename = &mut Some(relative_path);
                        }
                    },
                    RenameMode::To => {
                        let from_path = in_progress_rename.as_ref().expect("in_progress_rename has no value!");
                        let _ = rename_file(&workspace_dir, from_path, relative_path).await;
                        #[allow(unused_assignments)]
                        {
                            in_progress_rename = &mut None;
                        }
                        workspace_resource.restart();
                    },
                    _ => (),
                },
                _ => { },
            }
        },
        EventKind::Remove(_) => {
            let _ = delete_file(&workspace_dir, &file_path).await;
            workspace_resource.restart();
        },
        EventKind::Other => { },
    };
}