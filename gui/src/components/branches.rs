use std::path::PathBuf;

use common::{client::findbranches::find_branches, localconfig::localconfig::LocalConfig, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};

#[component]
pub fn branches(
    local_config: LocalConfig,
    workspace_resource: Resource<Option<Workspace>>,
    workspace_dir: PathBuf,
) -> Element {   
    let branches_resource_workspace_dir = workspace_dir.clone();
    let branches_resource = use_resource(move || {        
        let _ = workspace_resource();
        let workspace_dir = branches_resource_workspace_dir.clone();
        let local_config = local_config.clone();
        async move { 
            match find_branches(&local_config, &workspace_dir).await {
                Ok(branches) => branches,
                Err(err) => {
                    tracing::debug!("Error getting pending files: {:?}", err);
                    vec![]
                }
            }
        }
    });

    let branches = branches_resource.suspend()?.cloned();

    rsx! {
        ul { class: "list",
            for branch in branches {
                li { class: "list-row py-0.5", { branch.name } },
            }
        }
    }
}