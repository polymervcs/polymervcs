use std::path::PathBuf;

use common::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, client::{workspace::create_workspace, signout::signout}, get_workspace, localconfig::localconfig::*, open_workspace_db, workspace_db_path};
use commonui::components::icons::arrowrightonrectangle::ArrowRightOnRectangle;
use dioxus::prelude::*;

use crate::{components::{createworkspace, modals::modal, navbar::Navbar, navbarelement::NavbarElement}, localconfig::use_local_config};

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

    // Each workspace's db records the server it belongs to, so only those on this server are listed.
    let recent_workspaces = use_resource(move || async move {
        let current_server_url = server_url.cloned();
        // Workspaces that no longer exist are dropped from the list. Their dbs also can't be opened, as that would create empty ones.
        let (workspaces, missing_workspaces): (Vec<_>, Vec<_>) = local_config.workspaces().cloned().into_iter().partition(workspace_exists);
        if !missing_workspaces.is_empty() {
            local_config.workspaces().set(workspaces.clone());
        }

        let mut recent_workspaces = vec![];
        for workspace_dir in workspaces {
            match workspace_server_url(&workspace_dir).await {
                Ok(workspace_server_url) if workspace_server_url == current_server_url => recent_workspaces.push(workspace_dir),
                Ok(_) => {},
                Err(err) => error!("Failed to read the server of workspace {}: {err:#}", workspace_dir.display()),
            }
        }
        recent_workspaces
    });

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
    let open_recent_workspace = move |workspace_dir: PathBuf| {
        move |e: Event<MouseData>| {
            e.stop_propagation();
            if workspace_exists(&workspace_dir) {
                show_workspace(local_config, server_url.cloned(), workspace_dir.clone());
            } else {
                local_config.workspaces().write().retain(|dir| *dir != workspace_dir);
            }
        }
    };

    let onclick_create_workspace = move |e: Event<MouseData>| {
        e.stop_propagation();
        component_state.set(ComponentState::Creating(server_url.cloned()));
    };

    let onclick_sign_out = move |e: Event<MouseData>| {
        e.stop_propagation();
        async move {
            let _ = signout(&server_url.cloned(),);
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
                    if let Some(recent_workspaces) = recent_workspaces.read().as_ref().filter(|recent_workspaces| !recent_workspaces.is_empty()) {
                        // Fills the space above the buttons, scrolling once its workspaces overflow it.
                        div { class: "flex-1 min-h-0 flex flex-col",
                            ul { class: "menu flex-nowrap w-full flex-1 min-h-0 overflow-y-auto bg-base-200 rounded-box",
			    	            h2 { class: "menu-title", "Recent Workspaces" },
                                for workspace_dir in recent_workspaces.iter().cloned() {
                                    li { key: "{workspace_dir.display()}",
                                        button {
                                            r#type: "button",
                                            title: "{workspace_dir.display()}",
                                            onclick: open_recent_workspace(workspace_dir.clone()),
                                            div { class: "flex flex-col items-start min-w-0",
                                                span { class: "font-semibold",
                                                    { workspace_dir.file_name().map_or_else(|| workspace_dir.display().to_string(), |name| name.to_string_lossy().into_owned()) }
                                                }
                                                span { class: "text-xs opacity-60 truncate max-w-full",
                                                    "{workspace_dir.display()}"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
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

fn workspace_exists(workspace_dir: &PathBuf) -> bool {
    workspace_db_path(workspace_dir).try_exists().unwrap_or(false)
}

async fn workspace_server_url(workspace_dir: &PathBuf) -> Result<ServerUrl, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    Ok(get_workspace(&mut workspace_db).await?.server_url)
}

fn show_workspace(local_config: Store<LocalConfig>, server_url: ServerUrl, workspace_dir: PathBuf) {
    // Moves an already-listed workspace to the front, so the list stays ordered by most recently opened.
    local_config.workspaces().with_mut(|workspaces| {
        workspaces.retain(|dir| *dir != workspace_dir);
        workspaces.insert(0, workspace_dir.clone());
    });
    *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
        server_url,
        gui_view: GuiViewState::Workspace(WorkspaceViewState { workspace_dir, ..Default::default() }),
    });
}
