use std::path::PathBuf;

use common::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, client::{workspace::create_workspace, signout::signout}, localconfig::localconfig::*, open_workspace_db};
use commonui::components::icons::arrowrightonrectangle::ArrowRightOnRectangle;
use dioxus::prelude::*;

use crate::{components::{createworkspace, modal, navbar::Navbar, navbarelement::NavbarElement}, localconfig::use_local_config};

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
    server_url: ServerUrl,
    login_session: LoginSession,
) -> Element {
    let local_config = use_local_config();

    let mut component_state = use_signal(|| ComponentState::None);

    let open_workspace_server_url = server_url.clone();
    let open_workspace = move |e: Event<FormData>| {
        e.stop_propagation();
        let server_url = open_workspace_server_url.clone();
        spawn(async move {
            component_state.set(ComponentState::Opening);

            let files = e.data.files();
            let Some(workspace_dir) = files.get(0) else { return; };
            let workspace_dir = workspace_dir.path();

            if let Err(err) = open_workspace_db(&workspace_dir).await {
                component_state.set(ComponentState::Result(Some(err)));
                return;
            };

            local_config.workspaces().write().insert(workspace_dir.clone());
            *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
                server_url,
                gui_view: GuiViewState::Workspace(WorkspaceViewState { workspace_dir, ..Default::default() }),
            });
            component_state.set(ComponentState::Result(None));
        });
    };

    let onclick_create_workspace_server_url = server_url.clone();
    let onclick_create_workspace = move |e: Event<MouseData>| {
        e.stop_propagation();
        component_state.set(ComponentState::Creating(onclick_create_workspace_server_url.clone()));
    };

    let onclick_sign_out_server_url = server_url.clone();
    let onclick_sign_out = move |e: Event<MouseData>| {
        e.stop_propagation();
        let server_url = onclick_sign_out_server_url.clone();
        async move {
            let _ = signout(&server_url);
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

            let workspace_dir = root_dir.join(name);
            local_config.workspaces().write().insert(workspace_dir.clone());
            *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
                server_url,
                gui_view: GuiViewState::Workspace(WorkspaceViewState { workspace_dir, ..Default::default() }),
            });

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
                    {server_url.server_url}
                },
            }

            div {
                class: "h-full flex flex-col",
                div { class: "grid grid-cols-1 h-screen w-screen p-16 gap-4 place-content-center",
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
                },
            }

            if let ComponentState::Creating(selected) = &*component_state.read() {
                modal::modal {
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
