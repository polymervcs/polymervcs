use std::path::PathBuf;

use common::{client::findcommits::find_commits, localconfig::localconfig::LocalConfig, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};

#[component]
pub fn commits(
    local_config: LocalConfig,
    _workspace: Workspace,
    workspace_dir: PathBuf,
) -> Element {
    let commits_resource_workspace_dir = workspace_dir.clone();
    let commits_resource = use_resource(move || {
        let workspace_dir = commits_resource_workspace_dir.clone();
        let local_config = local_config.clone();
        async move { 
            match find_commits(&local_config, &workspace_dir).await {
                Ok(commits) => commits,
                Err(err) => {
                    tracing::debug!("Error getting pending files: {:?}", err);
                    vec![]
                }
            }
        }
    });

    let commits = commits_resource.suspend()?.cloned();

    rsx! {
        ul { class: "list",
            for commit in commits {
                li { class: "list-row py-0.5", { commit.commit_id.0.to_string() }, " | ", { commit.message } },
            }
        }
    }
}