use dioxus::{logger::tracing, prelude::*};

use crate::components::branchexplorer::{commit, CommitPosition};

#[component]
pub fn datecolumn(
    row: usize,
    column: usize,
) -> Element {
    let row = row + 1;

    let inner_cols = 3;

    rsx! {
        div { class: format!("odd:primary even:bg-base-200"),
            grid_column_start: column,
            grid_row_start: row,
            div { display: "flex",
                div {
                    display: "grid",
                    grid_template_columns: format!("repeat({inner_cols}, minmax(0, 1fr))"),
                    grid_template_rows: format!("repeat(1, minmax(0, 1fr))"),
                    commit::commit { 
                        commit_position: CommitPosition::First
                    },                  
                    commit::commit { 
                        commit_position: CommitPosition::InBetween
                    },                  
                    commit::commit { 
                        commit_position: CommitPosition::Last
                    },     
                }
            }            
        },
    }
}