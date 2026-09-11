use std::path::PathBuf;

use common::{
    PVCS_ROOT_DIR, auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, client::branch::branch, db::{
        branch::Branch,
        commit::Commit,
    }, localconfig::localconfig::*, workspace::op::{
        addfile::add_file,
        changefile::change_file,
        deletefile::delete_file,
    }, workspace_db_path, workspace_relative_path
};
use commonui::components::icons::arrowrightonrectangle::ArrowRightOnRectangle;
use dioxus::prelude::*;

use notify::{event::{ModifyKind, RenameMode}, Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use path_slash::PathBufExt;
use tokio::sync::mpsc::channel;

use crate::{components::{branches, branchexplorer, commits, createbranch, debug, modal, navbar::Navbar, navbarelement::NavbarElement, pendingchanges}, hooks::useworkspaceresource::{WorkspaceResource, use_workspace_resource}, localconfig::use_local_config};

#[derive(Debug)]
pub(crate) enum ComponentState {
    None,
    CreatingBranch,
    Result(Option<anyhow::Error>),
}

#[component]
pub fn workspace(
    server_url: ServerUrl,
    login_session: LoginSession,
    workspace_view: Store<WorkspaceViewState>,
) -> Element {
    let local_config = use_local_config();
    let workspace_dir = workspace_view.workspace_dir().cloned();

    if !workspace_db_path(&workspace_dir).try_exists().unwrap_or(false) {
        local_config.workspaces().write().remove(&workspace_dir);
        *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
            server_url: server_url.clone(),
            gui_view: GuiViewState::Home,
        });
        return rsx! { };
    }

    let workspace_resource = use_workspace_resource(workspace_dir.clone());

    let (workspace, (parent_branch, _), parent_commit) = match workspace_resource.suspend()?.read().as_ref() {
        Ok(workspace) => workspace.clone(),
        Err(err) => {
            error!("Error opening workspace: {:?}", err);
            return rsx! { }
        },
    };

    let mut component_state = use_signal(|| ComponentState::None);

    let undo_in_progress = use_signal(|| false);
    let switch_in_progress = use_signal(|| false);

    let on_create_branch_dir = workspace_dir.clone();
    let on_create_branch = move |e: (ServerUrl, String, Branch, Option<Commit>)| {
        debug!("Creating New Branch");
        let dir = on_create_branch_dir.clone();
        let name = e.1;
        spawn(async move {
            match branch(name, &dir).await {
                Ok(_) => {
                    component_state.set(ComponentState::None)
                },
                Err(err) => {
                    debug!("Error Creating Branch: {:?}", err);
                    component_state.set(ComponentState::Result(Some(err)));
                },
            }
        });
    };

    spawn_workspace_watcher(
        workspace_dir.clone(),
        workspace_resource,
        switch_in_progress,
        undo_in_progress,
    );

    let onclick_home_url = server_url.clone();
    let onclick_home = move |e: Event<MouseData>| {
        e.prevent_default();
        *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
            server_url: onclick_home_url.clone(),
            gui_view: GuiViewState::Home,
        });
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
                div {
                    class: "h-screen w-screen",
                    div {
                        class: "flex flex-row m-auto gap-2",
                        "Loading Workspace"
                        span {
                            class: "loading loading-xs loading-spinner text-primary"
                        }
                    }
                }
            },
            Navbar {
                button {
                    class: "btn btn-ghost bg-neutral",
                    r#type: "button",
                    onclick: onclick_home,
                    ArrowRightOnRectangle {
                        class: "h-[1em]",
                    }
                    "Home"
                }
                NavbarElement {
                    "{login_session.user.email}"
                }
                NavbarElement {
                    {format!("{} @ {}", &parent_branch.name, &workspace.server_url.server_url)}
                }
            }
            div {
                class: "tabs tabs-border h-full focus:outline-none",
                tabindex: "-1",
                onkeydown: onkeydown_create_branch,
                input {
                    r#type: "radio",
                    name: "workspace",
                    class: "tab",
                    aria_label: "Pending Changes",
                    checked: true,
                }
                div { class: "tab-content p-2",
                    pendingchanges::pending_changes {
                        workspace_resource,
                        workspace_view,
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
                        workspace_resource,
                        workspace_dir: workspace_dir.clone(),
                        parent_commit: parent_commit.clone(),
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
                        workspace_resource,
                        workspace_dir: workspace_dir.clone(),
                        parent_commit: parent_commit.clone(),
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
                            server_url,
                            login_session,
                            workspace_dir,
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

fn spawn_workspace_watcher(
    workspace_dir: PathBuf,
    workspace_resource: WorkspaceResource,
    switch_in_progress: Signal<bool>,
    undo_in_progress: Signal<bool>,
) {
    let mut workspace_resource = workspace_resource.clone();
    spawn(async move {
        let (tx, mut rx) = channel(16);

        let watcher_workspace_dir = workspace_dir.clone();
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

        watcher.watch(&workspace_dir, RecursiveMode::Recursive).unwrap();
        // watcher should stop watching on drop

        let in_progress_rename = use_signal(|| None);
        while let Some(ev) = rx.recv().await {
            if *undo_in_progress.peek() { continue; };
            if *switch_in_progress.peek() { continue; };

            for file_path in &ev.paths {
                handle_file(&workspace_dir, file_path, &ev.kind, in_progress_rename).await;
            }
            if ev.paths.len() > 0 {
                workspace_resource.restart();
            }
        }
    });
}

#[inline(always)]
async fn handle_file(
    workspace_dir: &PathBuf,
    file_path: &PathBuf,
    kind: &EventKind,
    mut in_progress_rename: Signal<Option<String>>,
) {
    //debug!("path: {:?} | kind: {:?}", file_path, kind);
    let relative_path = String::from(workspace_relative_path(workspace_dir, file_path).to_slash_lossy());
    match kind {
        EventKind::Any => { },
        EventKind::Access(_) => { },
        EventKind::Create(_) => {
            let _ = add_file(workspace_dir, &file_path, relative_path).await;
        },
        EventKind::Modify(modify_kind) => {
            //debug!("path: {:?} | modify kind: {:?}", file_path, modify_kind);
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
                                    debug!("RenameMode::From: {:?}", relative_path);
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
