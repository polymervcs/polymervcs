use dioxus::{logger::tracing, prelude::*};

use crate::components::branchexplorer::{commit, CommitPosition, CommitMountedDataMap};

#[component]
pub fn datecolumn(
    row: usize,
    column: usize,
    commit_mounted_data: Signal<CommitMountedDataMap>,
) -> Element {
    let row = row + 1;
    let bg = if column % 2 == 0 {
        "bg-base-200"
    } else {
        "bg-base-100"   
    };

    let inner_cols = 4;

    rsx! {
        div { class: bg,
            grid_column_start: column,
            grid_row_start: row,
            div { display: "flex",
                div {
                    display: "grid",
                    grid_template_columns: format!("repeat({inner_cols}, auto)"),
                    grid_template_rows: format!("1fr"),
                    commit::commit { 
                        commit_position: CommitPosition::First,
                        branch_name: "/main/Branch-Name/",
                        commit_mounted_data
                    },
                    commit::commit { 
                        commit_position: CommitPosition::InBetween,
                        branch_name: "/main/Branch-Name/",
                        commit_mounted_data
                    },                  
                    commit::commit { 
                        commit_position: CommitPosition::InBetween,
                        branch_name: "/main/Branch-Name/",
                        commit_mounted_data
                    }, 
                    commit::commit { 
                        commit_position: CommitPosition::Last,
                        branch_name: "/main/Branch-Name/",
                        commit_mounted_data
                    },     
                }
            }            
        },
    }
}