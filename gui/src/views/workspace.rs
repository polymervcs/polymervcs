use std::path::PathBuf;

use common::{db::user::UserId, get_workspace, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace_db, pvcserror::PVCSError, workspace::{op::{addfile::add_file, changefile::change_file, deletefile::delete_file, renamefile::rename_file}, workspace::Workspace}, workspace_relative_path, PVCS_ROOT_DIR};
use dioxus::{html::g::prevent_default, logger::tracing, prelude::*};

use notify::{event::{ModifyKind, RenameMode}, Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use path_slash::PathBufExt;
use tokio::sync::mpsc::channel;
use url::Url;


use crate::components::{branches, branchexplorer, commits, pendingchanges};

#[component]
pub fn workspace(
    local_config: LocalConfig,
    user_id: UserId,
    url: Url,
    dir: PathBuf
) -> Element {
    let workspace_resource_dir = dir.clone();
    let mut workspace_resource: Resource<Result<Workspace, PVCSError>> = use_resource(move || {
        let workspace_dir = workspace_resource_dir.clone();
        async move {            
            let workspace_db = open_workspace_db(&workspace_dir)?;
            Ok(get_workspace(&workspace_db)?)
        }
    });

    let mut workspace_local_config = local_config.clone();  
    let workspace = match workspace_resource.suspend()?.read().as_ref() {
        Ok(workspace) => workspace.clone(),
        Err(err) => {
            tracing::debug!("Error opening workspace");

            let servers = local_config.get_servers(&user_id);
            let selected = if servers.len() == 1 {
                let server = servers.get(0).unwrap();
                let server = Url::parse(server).unwrap();
                Some(server)
            } else {
                None
            };

            workspace_local_config.sign_in_state = Some(SignInState::SignedIn(user_id, selected));
            let _ = workspace_local_config.write(&LocalConfig::path());
            return rsx! { };
        },
    };

    let undo_in_progress = use_signal(|| false);

    let workspace_dir = dir.clone();

    spawn(async move {       
        let (tx, mut rx) = channel(16);

        let watcher_workspace_dir = dir.clone();
        let mut watcher = RecommendedWatcher::new(
            move |ev: notify::Result<notify::Event>| {
                
                let tx = tx.clone();
                let Ok(ev) = ev else { return; };
                
                // Ignore any changes in PVCS_ROOT_DIR
                for path in &ev.paths {                
                    if workspace_relative_path(&watcher_workspace_dir, path).starts_with(PVCS_ROOT_DIR) {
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
        
        let in_progress_rename = use_signal(|| None);
        while let Some(ev) = rx.recv().await {
            if *undo_in_progress.peek() { continue; };

            for file_path in &ev.paths {
                handle_file(&dir, file_path, &ev.kind, in_progress_rename).await;
            }
            if ev.paths.len() > 0 {
                workspace_resource.restart();
            }
        }        
    });

    let onclick_home_url = url.clone();
    let onclick_local_config = local_config.clone();
    let onclick_home = move |e: Event<MouseData>| {
        e.prevent_default();
        let mut local_config = onclick_local_config.clone();
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(onclick_home_url.clone())));
        let _ = local_config.write(&LocalConfig::path());
    };

    let onkeydown = move|e: Event<KeyboardData>| {
        e.prevent_default();
        if !e.modifiers().ctrl() { return; };
        if e.code() != Code::KeyN { return; };
        tracing::debug!("ctrl+n");
    };

    rsx! {
        SuspenseBoundary {  
            fallback: |_| rsx! {
                div { class: "flex h-screen w-screen",
                    div { class: "flex flex-row m-auto gap-2",
                        "Loading Workspace",
                        span { class: "loading loading-xs loading-spinner text-primary" },
                    },
                },
            },
            div {
                class: "tabs tabs-border h-screen focus:outline-none",
                tabindex: "-1",
                onkeydown,
                input { r#type: "radio", onclick: onclick_home, name: "workspace", class: "tab", aria_label: "Home" },
                div { class: "tab-content", },

                input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Pending Changes", checked: true },
                div { class: "tab-content p-2",
                    pendingchanges::pending_changes {
                        local_config: local_config.clone(),
                        workspace_resource,
                        workspace_dir: workspace_dir.clone(),
                        undo_in_progress,
                    },                   
                },

                input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Branch Explorer" },
                div { class: "tab-content pt-2", 
                    branchexplorer::branch_explorer {  
                        local_config: local_config.clone(),
                        workspace_resource,
                        workspace: workspace.clone(),
                        workspace_dir: workspace_dir.clone(),
                    }
                },

                input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Branches" },
                div { class: "tab-content", 
                    branches::branches { 
                        local_config: local_config.clone(),
                        _workspace: workspace.clone(),
                        workspace_dir: workspace_dir.clone(),
                    }
                },

                input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Commits" },
                div { class: "tab-content", 
                    commits::commits { 
                        local_config: local_config.clone(),
                        workspace: workspace.clone(),
                        workspace_dir: workspace_dir.clone(),
                     }
                },
            }
        }
    } 
}

#[inline(always)]
async fn handle_file(
    workspace_dir: &PathBuf,
    file_path: &PathBuf,
    kind: &EventKind,
    mut in_progress_rename: Signal<Option<String>>,
) {
    tracing::debug!("path: {:?} | kind: {:?}", file_path, kind);
    let relative_path = String::from(workspace_relative_path(workspace_dir, file_path).to_slash_lossy());
    match kind {
        EventKind::Any => { },
        EventKind::Access(_) => { },
        EventKind::Create(_) => {
            let _ = add_file(workspace_dir, &file_path, relative_path).await;
        },
        EventKind::Modify(modify_kind) => {
            tracing::debug!("path: {:?} | modify kind: {:?}", file_path, modify_kind);            
            match modify_kind {
                ModifyKind::Any => {
                    let _ = change_file(&workspace_dir, &file_path).await;
                },
                ModifyKind::Name(rename_mode) => {
                    match rename_mode {
                        RenameMode::From => {
                            assert!(!in_progress_rename.cloned().is_some());
                            #[allow(unused_assignments)]
                            {
                                tracing::debug!("RenameMode::From: {:?}", relative_path);                             
                                in_progress_rename.set(Some(relative_path));
                            }
                        },
                        RenameMode::To => {
                            let from_path = in_progress_rename.peek().clone().expect("in_progress_rename has no value!");
                            let _ = rename_file(&workspace_dir, &from_path, relative_path).await;
                            #[allow(unused_assignments)]
                            {
                                in_progress_rename.set(None);
                            }
                        },
                        _ => (),
                    }
                },
                _ => { },
            }
        },
        EventKind::Remove(_) => {
            let _ = delete_file(&workspace_dir, &file_path).await;
        },
        EventKind::Other => { },
    };
}