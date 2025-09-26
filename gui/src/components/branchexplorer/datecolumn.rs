use dioxus::prelude::*;

use crate::components::branchexplorer::{commit, CommitPosition};

#[component]
pub fn datecolumn(
    row: usize,
    column: usize,
) -> Element {
    let row = row + 1;
    rsx! {
        div { class: format!("row-start-{row} col-start-{column} grid auto-cols-auto grid-flow-col w-full odd:bg-base-100 even:bg-base-200"),
            commit::commit { 
                commit_position: CommitPosition::First
            },                  
            commit::commit { 
                commit_position: CommitPosition::InBetween
            },                  
            commit::commit { 
                commit_position: CommitPosition::Last
            },     
        },
    }
}