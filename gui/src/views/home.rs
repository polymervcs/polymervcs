use std::path::PathBuf;

use common::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, client::{workspace::create_workspace, signout::signout}, localconfig::localconfig::*, open_workspace_db, paths::workspace_exists};
use commonui::components::icons::arrowrightonrectangle::ArrowRightOnRectangle;
use dioxus::prelude::*;

use crate::{components::{createworkspace, modals::modal, navbar::Navbar, navbarelement::NavbarElement, recentworkspaces::{RecentWorkspace, RecentWorkspaces, show_workspace, use_recent_workspaces}}, localconfig::use_local_config};

#[derive(Debug)]
enum ComponentState {
    None,
    Opening,
    Creating(ServerUrl),
    #[allow(dead_code)]
    Result(Option<anyhow::Error>),
}

#[component]
pub fn home(
    server_url: ReadStore<ServerUrl>,
    login_session: LoginSession,
) -> Element {
    let local_config = use_local_config();

    let mut component_state = use_signal(|| ComponentState::None);

    let recent_workspaces = use_recent_workspaces();

    let open_workspace = move |e: Event<FormData>| {
        e.stop_propagation();
        spawn(async move {
            component_state.set(ComponentState::Opening);

            let files = e.data.files();
            let Some(workspace_dir) = files.get(0) else { return; };
            let workspace_dir = workspace_dir.path();

            if let Err(err) = open_workspace_db(&workspace_dir).await {
                component_state.set(ComponentState::Result(Some(err)));
                return;
            };

            show_workspace(local_config, server_url.cloned(), workspace_dir);
            component_state.set(ComponentState::Result(None));
        });
    };

    // Existence is checked again here, since the workspace may have been deleted after the list loaded.
    let open_recent_workspace = move |recent_workspace: RecentWorkspace| {
        if workspace_exists(&recent_workspace.workspace_dir) {
            show_workspace(local_config, server_url.cloned(), recent_workspace.workspace_dir);
        } else {
            local_config.workspaces().write().retain(|dir| *dir != recent_workspace.workspace_dir);
        }
    };

    let onclick_create_workspace = move |e: Event<MouseData>| {
        e.stop_propagation();
        component_state.set(ComponentState::Creating(server_url.cloned()));
    };

    let onclick_sign_out = move |e: Event<MouseData>| {
        e.stop_propagation();
        async move {
            if let Err(err) = signout(&server_url.cloned()).await {
                error!("{err:#}");
            }
        }
    };

    let on_create_workspace = move |(server_url, root_dir, name)| {
        async move {
            debug!("Creating Workspace");
            let root_dir = PathBuf::from(root_dir);

            if let Err(err) = create_workspace(&server_url, &name, &root_dir,).await {
                error!("create_workspace() error: {:?}", err);
                component_state.set(ComponentState::Result(Some(err)));
                return;
            };

            show_workspace(local_config, server_url, root_dir.join(name));

            component_state.set(ComponentState::Result(None));
        }
    };

    // Each workspace's db records the server it belongs to, so only those on this server are listed.
    let current_server_url = server_url.cloned();
    let server_workspaces: Vec<_> = recent_workspaces.read().iter().flatten()
        .filter(|recent_workspace| recent_workspace.server_url == current_server_url)
        .cloned()
        .collect();

    rsx! {
        SuspenseBoundary {
            fallback: |_| rsx! {
                div {
                    class: "h-screen w-screen",
                    div {
                        class: "flex flex-row m-auto gap-2",
                        "Loading"
                        span {
                            class: "loading loading-xs loading-spinner text-primary"
                        }
                    }
                }
            },
            div { class: "flex flex-col h-screen w-screen",
                Navbar {
                    button {
                        class: "btn btn-ghost bg-neutral",
                        r#type: "button",
                        onclick: onclick_sign_out,
                        ArrowRightOnRectangle {
                            class: "h-[1em]",
                        }
                        "Sign out"
                    },
                    NavbarElement {
                        "{login_session.user.email}"
                    }
                    NavbarElement {
                        { (&*server_url.read()).server_url.to_string() }
                    },
                }

                div {
                    class: "flex-1 min-h-0 flex flex-col px-16 gap-4 py-8 justify-center",
                    if !server_workspaces.is_empty() {
                        RecentWorkspaces {
                            recent_workspaces: server_workspaces,
                            onselect: open_recent_workspace,
                        }
                    }
                    label {
                        class: "btn btn-neutral",
                        r#for: "open-workspace",
                        input {
                            r#type: "file",
                            onchange: open_workspace,
                            directory: true,
                            id: "open-workspace",
                            hidden: true
                        },
                        "Open Workspace",
                    }
                    button {
                        onclick: onclick_create_workspace,
                        class: "btn btn-primary",
                        "Create Workspace"
                    },
                }
            }

            if let ComponentState::Creating(selected) = &*component_state.read() {
                modal::Modal {
                    onclose: move || { component_state.set(ComponentState::None); },
                    header: rsx ! { "Create Workspace" },
                    body: rsx! {
                        createworkspace::create_workspace {
                            server_url: selected.clone(),
                            login_session,
                            on_create_workspace,
                        }
                    }
                }
            }
        }
    }
}
