use std::{collections::HashMap, path::PathBuf};

use common::{client::{findcommits::find_commits_and_display_data, FindCommitsAndDisplayData}, db::{commit::CommitId, onetomany::branchparents::Parent}, localconfig::localconfig::LocalConfig, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};

#[component]
pub fn commits(
    local_config: LocalConfig,
    workspace: Workspace,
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
                    FindCommitsAndDisplayData::default()
                }
            };

            commits_display_data
        }
    });

    let find_commits_and_display_data = commits_display_data_resource.suspend()?.cloned();

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                table { class: "table table-auto table-pin-rows",
                    thead {
                        tr { class: "bg-base-200 text-sm", 
                            th { class: "min-w-12 text-left p-1", "ID" },
                            td { class: "min-w-36 text-left p-1", "User" },
                            th { class: "min-w-84 text-left p-1", "Message" },
                            td { class: "min-w-36 text-left p-1", "Branch" },
                            td { class: "min-w-48 text-left p-1", "Creation Date" },
                        }
                    },
                    tbody {
                        class: "text-xs",
                        for commit_display_data in find_commits_and_display_data.commits {
                            tr {
                                class: get_text_class(&workspace.working_parent, &commit_display_data.commit.commit_id),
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
}

fn get_text_class(working_parent: &Parent, commit_id: &CommitId) -> String {
    let Parent::Commit(parent_commit_id) = working_parent else { return "".to_string() };
    if parent_commit_id != commit_id { return "".to_string() }
    
    "font-bold".to_string()
}