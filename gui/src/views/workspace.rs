use std::{path::PathBuf, rc::Rc};

use common::{PVCS_ROOT_DIR, db::{branch::Branch, commit::Commit, user::UserId}, get_working_parent_branch_and_commit, get_workspace_from_rw, localconfig::localconfig::{LocalConfig, SignInState}, open_db, open_workspace_db, pvcserror::PVCSError, workspace::{op::{addfile::add_file, changefile::change_file, deletefile::delete_file, renamefile::rename_file}, workspace::Workspace}, workspace_relative_path};
use dioxus::{logger::tracing, prelude::*};

use notify::{event::{ModifyKind, RenameMode}, Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use path_slash::PathBufExt;
use tokio::sync::mpsc::channel;
use url::Url;

use crate::components::{branches, branchexplorer, commits, createbranch, debug, modal, pendingchanges};

pub(crate) type WorkspaceResource = Resource<Result<(Workspace, (Branch, String), Option<Commit>), PVCSError>>;

#[derive(Debug)]
pub(crate) enum ComponentState {
    None,
    CreatingBranch,
    Result(Option<PVCSError>),
}

#[component]
pub fn workspace(
    local_config: Rc<LocalConfig>,
    user_id: UserId,
    url: Url,
    dir: PathBuf
) -> Element {
    let workspace_resource_dir = dir.clone();
    let mut workspace_resource: WorkspaceResource = use_resource(move || {
        let workspace_dir = workspace_resource_dir.clone();
        async move {            
            let db = open_db(&workspace_dir)?;
            let db_r = db.r_transaction()?;

            let workspace_db = open_workspace_db(&workspace_dir)?;
            let workspace = get_workspace_from_rw(&workspace_db.rw_transaction()?)?;

            let ((parent_branch, parent_branch_full_name), parent_commit) = get_working_parent_branch_and_commit(&db_r, &workspace.working_parent)?; 
            Ok((workspace, (parent_branch, parent_branch_full_name), parent_commit))
        }
    });

    let local_config_workspace = local_config.clone();  
    let (workspace, (parent_branch, _), parent_commit) = match workspace_resource.suspend()?.read().as_ref() {
        Ok(workspace) => workspace.clone(),
        Err(err) => {
            tracing::debug!("Error opening workspace: {:?}", err);

            let mut local_config = (*local_config_workspace).clone();
            let servers = local_config.get_servers(&user_id);
            let selected = if servers.len() == 1 {
                let server = servers.get(0).unwrap();
                let server = Url::parse(server).unwrap();
                Some(server)
            } else {
                None
            };

            local_config.sign_in_state = Some(SignInState::SignedIn(user_id, selected));
            let _ = local_config.write(&LocalConfig::path());
            return rsx! {};
        },
    };
    let workspace = Rc::new(workspace);

    let mut component_state = use_signal(|| ComponentState::None);

    let undo_in_progress = use_signal(|| false);
    let switch_in_progress = use_signal(|| false);

    let workspace_dir = dir.clone();

    let on_create_branch_dir = dir.clone();
    let on_create_branch_local_config = local_config.clone();
    let on_create_branch = move |e: (Url, String, Branch, Option<Commit>)| {
        tracing::debug!("Creating New Branch");
        let local_config = on_create_branch_local_config.clone();
        let dir = on_create_branch_dir.clone();
        let name = e.1;
        spawn(async move {
            match common::client::branch::branch(&local_config, name, &dir).await {
                Ok(_) => {
                    component_state.set(ComponentState::None)
                },
                Err(err) => {
                    tracing::debug!("Error Creating Branch: {:?}", err);
                    component_state.set(ComponentState::Result(Some(err)));
                },
            }
        });
    };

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
            if *switch_in_progress.peek() { continue; };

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
        let mut local_config = (*onclick_local_config).clone();
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, Some(onclick_home_url.clone())));
        let _ = local_config.write(&LocalConfig::path());
    };

    let onkeydown_create_branch = move|e: Event<KeyboardData>| {
        if !e.modifiers().ctrl() { return; };
        if e.code() != Code::KeyN { return; };
        
        e.prevent_default();
        component_state.set(ComponentState::CreatingBranch);
    };

    let onclick_create_branch = use_callback(move|e: MouseEvent| {
        e.prevent_default();
        component_state.set(ComponentState::CreatingBranch);
    });

    rsx! {
        SuspenseBoundary {
            fallback: |_| rsx! {
                div { class: "flex h-screen w-screen",
                    div { class: "flex flex-row m-auto gap-2",
                        "Loading Workspace"
                        span { class: "loading loading-xs loading-spinner text-primary" }
                    }
                }
            },
            div { class: "flex bg-base-300 text-sm",
                div { class: "m-1",
                    {format!("{} @ {}", &parent_branch.name, &workspace.repository_url)}
                }
            }
            div {
                class: "tabs tabs-border h-full focus:outline-none",
                tabindex: "-1",
                onkeydown: onkeydown_create_branch,
                input {
                    r#type: "radio",
                    onclick: onclick_home,
                    name: "workspace",
                    class: "tab",
                    aria_label: "Home",
                }
                div { class: "tab-content" }

                input {
                    r#type: "radio",
                    name: "workspace",
                    class: "tab",
                    aria_label: "Pending Changes",
                    checked: true,
                }
                div { class: "tab-content p-2",
                    pendingchanges::pending_changes {
                        local_config: local_config.clone(),
                        workspace_resource,
                        workspace_dir: workspace_dir.clone(),
                        undo_in_progress,
                        onclick_create_branch,
                    }
                }

                input {
                    r#type: "radio",
                    name: "workspace",
                    class: "tab",
                    aria_label: "Branch Explorer",
                }
                div { class: "tab-content pt-2",
                    branchexplorer::branch_explorer {
                        local_config: local_config.clone(),
                        workspace_resource,
                        workspace_dir: workspace_dir.clone(),
                    }
                }

                input {
                    r#type: "radio",
                    name: "workspace",
                    class: "tab",
                    aria_label: "Branches",
                }
                div { class: "tab-content",
                    branches::branches {
                        local_config: local_config.clone(),
                        workspace_resource,
                        workspace_dir: workspace_dir.clone(),
                        parent_branch: parent_branch.clone(),
                    }
                }

                input {
                    r#type: "radio",
                    name: "workspace",
                    class: "tab",
                    aria_label: "Commits",
                }
                div { class: "tab-content",
                    commits::commits {
                        local_config: local_config.clone(),
                        workspace_resource,
                        workspace_dir: workspace_dir.clone(),
                        workspace: workspace.clone(),
                        switch_in_progress,
                    }
                }

                input {
                    r#type: "radio",
                    name: "workspace",
                    class: "tab",
                    aria_label: "Debug",
                }
                div { class: "tab-content",
                    debug::debug {  
                        local_config: local_config.clone(),
                        workspace_dir: workspace_dir.clone(),
                    }
                }
            }
            if let ComponentState::CreatingBranch = &*component_state.read() {
                modal::modal {
                    onclose: move || {
                        component_state.set(ComponentState::None);
                    },
                    header: rsx! { "Create Branch" },
                    body: rsx! {
                        createbranch::create_branch {
                            workspace_state: component_state,
                            url,
                            user_id,
                            parent_branch: parent_branch.clone(),
                            parent_commit: parent_commit.clone(),
                            on_create_branch,
                        }
                    },
                }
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
    //tracing::debug!("path: {:?} | kind: {:?}", file_path, kind);
    let relative_path = String::from(workspace_relative_path(workspace_dir, file_path).to_slash_lossy());
    match kind {
        EventKind::Any => { },
        EventKind::Access(_) => { },
        EventKind::Create(_) => {
            let _ = add_file(workspace_dir, &file_path, relative_path).await;
        },
        EventKind::Modify(modify_kind) => {
            //tracing::debug!("path: {:?} | modify kind: {:?}", file_path, modify_kind);            
            match modify_kind {
                ModifyKind::Any => {
                    let _ = change_file(&workspace_dir, &file_path).await;
                },
                ModifyKind::Name(rename_mode) => {
                    match rename_mode {
                        RenameMode::From => {
                            #[cfg(unix)]
                            {
                                let _ = delete_file(&workspace_dir, &file_path).await;
                            }
                            #[cfg(not(unix))]
                            {
                                assert!(!in_progress_rename.cloned().is_some());
                                #[allow(unused_assignments)]
                                {
                                    tracing::debug!("RenameMode::From: {:?}", relative_path);                             
                                    in_progress_rename.set(Some(relative_path));
                                }
                            }
                        },
                        RenameMode::To => {
                            #[cfg(unix)]
                            {
                                let _ = add_file(&workspace_dir, &file_path, relative_path).await;
                            }
                            #[cfg(not(unix))]
                            {
                                let from_path = in_progress_rename.peek().clone().expect("in_progress_rename has no value!");
                                let _ = rename_file(&workspace_dir, &from_path, relative_path).await;
                                #[allow(unused_assignments)]
                                {
                                    in_progress_rename.set(None);
                                }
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