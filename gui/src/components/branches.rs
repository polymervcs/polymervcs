use std::path::PathBuf;

use common::{client::{BranchDisplayData, findbranches::find_branches_and_display_data}, db::{branch::Branch, onetomany::branchparents::Parent}, localconfig::localconfig::LocalConfig, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};

#[component]
pub fn branches(
    local_config: LocalConfig,
    _workspace: Workspace,
    workspace_dir: PathBuf,
    parent_branch: Branch,
) -> Element {   
    let branches_resource_workspace_dir = workspace_dir.clone();
    let branches_display_data_resource = use_resource(move || {
        let workspace_dir = branches_resource_workspace_dir.clone();
        async move {
            match find_branches_and_display_data(&workspace_dir).await {
                Ok(branches_display_data) => branches_display_data,
                Err(err) => {
                    tracing::debug!("Error getting branches display data: {:?}", err);
                    vec![]
                }
            }
        }
    });

    let branches_display_data = branches_display_data_resource.suspend()?.cloned();

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                table { class: "table table-auto table-pin-rows",
                    thead {
                        tr { class: "bg-base-200 text-sm",
                            td { class: "min-w-36 text-left p-1", "Branch" }
                            td { class: "min-w-36 text-left p-1", "User" }
                            td { class: "min-w-48 text-left p-1", "Creation Date" }
                            th { class: "min-w-12 text-left p-1", "ID" }
                        }
                    }
                    tbody {
                        for branch_display_data in &branches_display_data {
                            tr { class: get_text_class(&parent_branch, branch_display_data),
                                td { class: "min-w-36 p-1",
                                    {branch_display_data.branch.name.clone()}
                                }
                                td { class: "min-w-36 p-1", "" }
                                td { class: "min-w-48 p-1",
                                    {branch_display_data.branch.creation_time.0.to_string()}
                                }
                                td { class: "min-w-12 p-1",
                                    {branch_display_data.branch.branch_id.0.to_string()}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn get_text_class(parent_branch: &Branch, branch_display_data: &BranchDisplayData) -> String {
    if parent_branch.branch_id == branch_display_data.branch.branch_id {
        "font-bold".to_string()
    } else {
        String::new()
    }    
}