use std::{collections::HashMap, path::PathBuf};

use common::{client::findcommits::find_commits_and_display_data, localconfig::localconfig::LocalConfig, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};

#[component]
pub fn commits(
    local_config: LocalConfig,
    _workspace: Workspace,
    workspace_dir: PathBuf,
) -> Element {
    let commits_resource_workspace_dir = workspace_dir.clone();
    let commits_display_data_resource = use_resource(move || {
        let workspace_dir = commits_resource_workspace_dir.clone();
        async move {
            let commits_display_data = match find_commits_and_display_data(&workspace_dir).await {
                Ok(c) => c,
                Err(err) => {
                    tracing::debug!("Error getting commits display data: {:?}", err);
                    (vec![], HashMap::new())
                }
            };

            commits_display_data
        }
    });

    let (commits_display_data, _) = commits_display_data_resource.suspend()?.cloned();

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                table { class: "table table-auto table-pin-rows" },
                    thead {
                        tr { class: "bg-base-200", 
                            th { class: "min-w-12 text-left p-1", "ID" },
                            td { class: "min-w-36 text-left p-1", "User" },
                            th { class: "min-w-84 text-left p-1", "Message" },
                            td { class: "min-w-36 text-left p-1", "Branch" },
                            td { class: "min-w-48 text-left p-1", "Creation Date" },
                        }
                    }
                    tbody {
                        for commit_display_data in commits_display_data {
                            tr {
                                td { class: "min-w-12 p-1", 
                                    { commit_display_data.commit.commit_id.0.to_string() } 
                                },
                                td { class: "min-w-36 p-1", 
                                    { commit_display_data.user_email } 
                                }
                                td { class: "min-w-84 p-1", 
                                    { commit_display_data.commit.message } 
                                }
                                td { class: "min-w-36 p-1", 
                                    { commit_display_data.branch_name } 
                                }
                                td { class: "min-w-48 p-1", 
                                    { commit_display_data.commit.creation_time.0.to_string() } 
                                }
                            }
                        }
                    }
            }
        }
    }
}