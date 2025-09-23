use std::path::PathBuf;

use common::{client::findbranches::find_branches_and_display_data, localconfig::localconfig::LocalConfig, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};

#[component]
pub fn branches(
    local_config: LocalConfig,
    _workspace: Workspace,
    workspace_dir: PathBuf,
) -> Element {   
    let branches_resource_workspace_dir = workspace_dir.clone();
    let branches_display_data_resource = use_resource(move || {
        let workspace_dir = branches_resource_workspace_dir.clone();
        let local_config = local_config.clone();
        async move {
            let branches_display_data = match find_branches_and_display_data(&workspace_dir).await {
                Ok(b) => b,
                Err(err) => {
                    tracing::debug!("Error getting branches display data: {:?}", err);
                    vec![]
                }
            };

            branches_display_data
        }
    });

    let branches_display_data = branches_display_data_resource.suspend()?.cloned();

    rsx! {
        div { class: "overflow-x-hidden",
            div { class: "overflow-x-auto",
                table { class: "table table-auto table-pin-rows" },
                    thead {
                        tr { class: "bg-base-200", 
                            th { class: "min-w-12 text-left p-1", "ID" },
                            td { class: "min-w-36 text-left p-1", "Branch" },
                            td { class: "min-w-36 text-left p-1", "User" },
                            td { class: "min-w-48 text-left p-1", "Creation Date" },
                        }
                    }
                    tbody {
                        for branch_display_data in branches_display_data {
                            tr {
                                td { class: "min-w-12 p-1", 
                                    { branch_display_data.branch.branch_id.0.to_string() } 
                                },
                                td { class: "min-w-36 p-1", 
                                    { branch_display_data.branch.name } 
                                }
                                td { class: "min-w-36 p-1", 
                                    { branch_display_data.user_email } 
                                }
                                td { class: "min-w-48 p-1", 
                                    { branch_display_data.branch.creation_time.0.to_string() } 
                                }
                            }
                        }
                    }
            }
        }
    }
}