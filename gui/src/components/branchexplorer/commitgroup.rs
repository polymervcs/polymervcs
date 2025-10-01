use common::db::commit::Commit;
use dioxus::{logger::tracing, prelude::*};

use crate::components::branchexplorer::{commit, CommitMountedDataMap};

#[component]
pub fn commit_group(
    row: usize,
    column: usize,
    branch_name: String,
    commits: Vec<Commit>,
    commit_mounted_data: Signal<CommitMountedDataMap>,
) -> Element {
    let row = row + 1;
    let bg = if column % 2 == 0 {
        "bg-base-200"
    } else {
        "bg-base-100"   
    };

    let inner_cols = 4;
    let last = commits.len();

    rsx! {
        div { class: bg,
            grid_column_start: column,
            grid_row_start: row,
            div { display: "flex",
                div {
                    display: "grid",
                    grid_template_columns: format!("repeat({inner_cols}, auto)"),
                    grid_template_rows: format!("1fr"),
                    for (index, commit) in commits.iter().enumerate() {
                        commit::commit { 
                            branch_name: branch_name.clone(),
                            index,
                            last,
                            commit: commit.clone(),
                            commit_mounted_data,
                        },
                    } 
                }
            }            
        },
    }
}