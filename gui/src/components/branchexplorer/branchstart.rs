use common::client::BranchDisplayData;
use dioxus::prelude::*;

#[component]
pub fn branch_start(
    branch_display_data: BranchDisplayData,
    bg_class: String,
    grid_column_start: usize,
    grid_row_start: usize,
) -> Element {
    rsx! {
        div { class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(grid_column_start),
            grid_row_start: Some(grid_row_start),
            div { class: "absolute top-4 left-0 p-1 text-xs text-nowrap bg-info text-info-content rounded-sm",
                { branch_display_data.branch.name }
            },
            div { class: format!("bg-neutral h-1/4 w-full border-y-1 border-secondary border-l-1 rounded-l-sm border-r-1 rounded-r-sm") },
            div { class: "absolute h-8 flex justify-center items-center", },
        }        
    }
}