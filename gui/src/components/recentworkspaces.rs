use std::path::PathBuf;

use common::{auth::validation::serverurl::ServerUrl, localconfig::localconfig::*, paths::workspace_exists, workspace_server_url};
use commonui::components::icons::link::Link;
use dioxus::prelude::*;

use crate::localconfig::use_local_config;

#[derive(Debug, Clone, PartialEq)]
pub struct RecentWorkspace {
    pub workspace_dir: PathBuf,
    // Read from the workspace's db, which records the server it belongs to.
    pub server_url: ServerUrl,
}

impl RecentWorkspace {
    pub fn name(&self) -> String {
        self.workspace_dir.file_name().map_or_else(|| self.workspace_dir.display().to_string(), |name| name.to_string_lossy().into_owned())
    }
}

pub fn use_recent_workspaces() -> Resource<Vec<RecentWorkspace>> {
    let local_config = use_local_config();

    use_resource(move || async move {
        // Workspaces that no longer exist are dropped from the list. Their dbs also can't be opened, as that would create empty ones.
        let (workspaces, missing_workspaces): (Vec<_>, Vec<_>) = local_config.workspaces().cloned().into_iter().partition(|workspace_dir| workspace_exists(workspace_dir));
        if !missing_workspaces.is_empty() {
            local_config.workspaces().set(workspaces.clone());
        }

        let mut recent_workspaces = vec![];
        for workspace_dir in workspaces {
            match workspace_server_url(&workspace_dir).await {
                Ok(server_url) => recent_workspaces.push(RecentWorkspace { workspace_dir, server_url }),
                Err(err) => error!("Failed to read the server of workspace {}: {err:#}", workspace_dir.display()),
            }
        }
        recent_workspaces
    })
}

#[component]
pub fn RecentWorkspaces(
    recent_workspaces: Vec<RecentWorkspace>,
    #[props(default)]
    show_server_url: bool,
    selected: Option<PathBuf>,
    onselect: EventHandler<RecentWorkspace>,
    class: Option<String>,
) -> Element {
    let onclick_workspace = move |recent_workspace: RecentWorkspace| {
        move |e: Event<MouseData>| {
            e.stop_propagation();
            onselect.call(recent_workspace.clone());
        }
    };

    rsx! {
        // Fills the space it's given, scrolling once its workspaces overflow it.
        div { class: format!("flex-1 min-h-0 flex flex-col {}", class.unwrap_or_default()),
            ul { class: "menu flex-nowrap w-full flex-1 min-h-0 overflow-y-auto bg-base-200 rounded-box",
                h2 { class: "menu-title", "Recent Workspaces" },
                for recent_workspace in recent_workspaces {
                    li { key: "{recent_workspace.workspace_dir.display()}",
                        button {
                            class: if selected.as_ref() == Some(&recent_workspace.workspace_dir) { "menu-active" },
                            r#type: "button",
                            title: "{recent_workspace.workspace_dir.display()}",
                            onclick: onclick_workspace(recent_workspace.clone()),
                            div { class: "flex flex-col items-start min-w-0",
                                div { class: "flex items-center gap-2 min-w-0 max-w-full",
                                    span { class: "font-semibold shrink-0",
                                        "{recent_workspace.name()}"
                                    }
                                    if show_server_url {
                                        span { class: "flex items-center gap-1 text-xs min-w-0",
                                            Link {
                                                class: "h-[1em] shrink-0 opacity-50",
                                            }
                                            span { class: "truncate",
                                                "{recent_workspace.server_url.server_url}"
                                            }
                                        }
                                    }
                                }
                                span { class: "text-xs opacity-60 truncate max-w-full",
                                    "{recent_workspace.workspace_dir.display()}"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn show_workspace(local_config: Store<LocalConfig>, server_url: ServerUrl, workspace_dir: PathBuf) {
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
