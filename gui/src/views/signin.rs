use common::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl as AuthServerUrl}, client::sessionstore::save_session, localconfig::localconfig::*, paths::workspace_exists};
use commonui::components::{email::{Email, use_email_signal, use_email_validation}, password::{Password, use_password_signal, use_password_validation, use_password_visible_signal}, serverurl::{ServerUrl, use_server_url_signal, use_server_url_validation}};
use dioxus::prelude::*;

use crate::{SessionsVersion, components::{icons::folder::Folder, recentworkspaces::{RecentWorkspace, RecentWorkspaces, show_workspace, use_recent_workspaces}, settingsbutton::SettingsButton}, localconfig::use_local_config};

#[derive(Debug)]
enum ComponentState {
    None,
    SigningIn,
    Result(Result<LoginSession, anyhow::Error>),
}

#[component]
pub fn signin() -> Element {
    let local_config = use_local_config();
    let mut sessions_version = use_context::<SessionsVersion>().0;

    let mut component_state = use_signal(|| ComponentState::None);

    let mut server_url = use_server_url_signal();
    let email = use_email_signal();
    let password = use_password_signal();
    let mut password_visible = use_password_visible_signal();

    let server_url_validation = use_server_url_validation(server_url);
    let email_validation = use_email_validation(email);
    let password_validation = use_password_validation(password);
    let has_any_validation_errors = use_memo(move || {
        (&*server_url_validation.read()).is_err()
        || (&*email_validation.read()).is_err()
        || (&*password_validation.read()).is_err()
    });

    let recent_workspaces = use_recent_workspaces();
    let mut selected_workspace = use_signal(|| None::<RecentWorkspace>);
    // Only opened while the server url still matches the selected workspace's, so editing the url away from it deselects it.
    let workspace_to_open = use_memo(move || {
        let typed = AuthServerUrl::new(&server_url.read().server_url).ok();
        selected_workspace.read().clone()
            .filter(|recent_workspace| typed.is_some() && AuthServerUrl::new(&recent_workspace.server_url.server_url).ok() == typed)
    });

    let onselect_workspace = move |recent_workspace: RecentWorkspace| {
        // Selecting the selected workspace again deselects it, clearing the server url it filled in.
        if workspace_to_open.read().as_ref() == Some(&recent_workspace) {
            selected_workspace.set(None);
            server_url.write().server_url.clear();
        } else {
            server_url.set(recent_workspace.server_url.clone());
            selected_workspace.set(Some(recent_workspace));
        }
    };

    let onsubmit = move |e: Event<FormData>| {
        async move {
            use common::client::signin::signin;
            e.prevent_default();
            password_visible.set(false);
            if *has_any_validation_errors.read() { return ;}

            // Read up front, so selecting another workspace while signing in doesn't change where this sign in leads.
            let Ok(server_url) = AuthServerUrl::new(&server_url.read().server_url) else { return; };
            let workspace_to_open = workspace_to_open.cloned();

            component_state.set(ComponentState::SigningIn);

            let signed_in = match signin(&server_url, &email.cloned(), &password.cloned()).await {
                Ok(login_session) => save_session(&server_url, &login_session).await.map(|()| login_session),
                Err(err) => Err(err),
            };
            match signed_in {
                Ok(login_session) => component_state.set(ComponentState::Result(Ok(login_session))),
                Err(err) => {
                    error!("{err:#}");
                    component_state.set(ComponentState::Result(Err(err)));
                    return;
                },
            }

            *sessions_version.write() += 1;
            match workspace_to_open {
                // Existence is checked again here, since the workspace may have been deleted after the list loaded.
                Some(recent_workspace) if workspace_exists(&recent_workspace.workspace_dir) => {
                    show_workspace(local_config, server_url, recent_workspace.workspace_dir);
                },
                _ => {
                    *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
                        server_url,
                        gui_view: GuiViewState::Home,
                    });
                },
            }
        }
    };

    let sign_in_state = &*component_state.read();

    rsx! {
        div { class: "bg-base-100",
            SettingsButton {
                class: "absolute top-0 right-0",
            }
            div {
                class: "prose flex flex-col min-w-screen h-screen m-auto py-8 gap-4 justify-center",
                h1 {
                    class: "text-center font-title font-bold",
                    "PolymerVCS"
                },
                if let Some(recent_workspaces) = recent_workspaces.read().as_ref().filter(|recent_workspaces| !recent_workspaces.is_empty()) {
                    RecentWorkspaces {
                        class: "not-prose px-16",
                        recent_workspaces: recent_workspaces.clone(),
                        show_server_url: true,
                        selected: workspace_to_open.read().as_ref().map(|recent_workspace| recent_workspace.workspace_dir.clone()),
                        onselect: onselect_workspace,
                    }
                }
                form {
                    class: "px-16 gap-4",
                    onsubmit: onsubmit,
                    ServerUrl {
                        server_url,
                        server_url_validation,
                    },
                    if let Some(recent_workspace) = workspace_to_open.read().as_ref() {
                        fieldset {
                            class: "fieldset min-w-0",
                            div {
                                class: "input w-full min-w-0 bg-base-200 cursor-default",
                                title: "{recent_workspace.workspace_dir.display()}",
                                Folder {
                                    class: "h-[1em] shrink-0 opacity-50",
                                }
                                span { class: "shrink-0",
                                    "{recent_workspace.name()}"
                                }
                                span { class: "text-xs opacity-60 truncate",
                                    "{recent_workspace.workspace_dir.display()}"
                                }
                            }
                        }
                    }
                    Email {
                        email,
                        email_validation
                    },
                    Password {
                        password,
                        password_visible,
                    },
                    button {
                        class: "btn btn-submit w-full",
                        r#type: "submit",
                        disabled: &*has_any_validation_errors.read(),
                        "Submit",
                    },
                    // Always takes up room, so nothing moves when the spinner or alert appears, and they stay in the window
                    // even when the recent workspaces push the form to the bottom.
                    div {
                        class: "mt-4 min-h-12 flex items-center justify-center",
                        if let ComponentState::SigningIn = sign_in_state {
                            span {
                                class: "loading loading-xl loading-spinner text-primary"
                            },
                        }
                        if let ComponentState::Result(Err(_)) = sign_in_state {
                            div {
                                class: "alert alert-error w-full", role: "alert",
                                span {
                                    "Sign in Failed. Please check your username and password."
                                },
                            },
                        }
                    }
                }
            }
        }
    }
}
