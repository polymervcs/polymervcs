pub mod branch;
pub mod commit;
pub mod datecolumn;
pub mod datecolumntitle;

use std::{collections::HashSet, path::PathBuf};

use common::{client::findcommits::find_commits_and_display_data, db::{branch::BranchId, commit::CommitId}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::workspace::Workspace};
use dioxus::{logger::tracing, prelude::*};

enum BranchExplorerSelection {
    None,
    Commit(CommitId),
    Branch(BranchId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CommitPosition {
    First,
    InBetween,
    Last
}

#[component]
pub fn branch_explorer(
    local_config: LocalConfig,
    workspace_resource: Resource<Result<Workspace, PVCSError>>,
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
                    vec![]
                }
            };
            
            commits_display_data
        }
    });
    let commits_display_data = commits_display_data_resource.suspend()?.cloned();
    
    let dates = commits_display_data.iter()
        .map(|c| c.commit.creation_time.clone())
        .collect::<HashSet<_>>();

    let selection = use_signal(|| BranchExplorerSelection::None);
    
    let onclick_refresh = move |e: Event<MouseData>| {
        e.prevent_default();
        workspace_resource.restart();
    };
    
    rsx! {
        div { class: "grid auto-cols-max grid-flow-col-dense px-2",
                datecolumntitle::datecolumntitle {  
                    date: "2025-09-25".to_string(),
                },
                datecolumntitle::datecolumntitle {  
                    date: "2025-09-25".to_string(),
                },
                datecolumntitle::datecolumntitle {  
                    date: "2025-09-25".to_string(),
                },
                datecolumntitle::datecolumntitle {  
                    date: "2025-09-25".to_string(),
                },
                               
                datecolumn::datecolumn {
                    row: 1, column: 1,
                },  
            }      
    }
}