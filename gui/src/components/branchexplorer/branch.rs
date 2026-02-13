use dioxus::{logger::tracing, prelude::*};

use common::client::BranchDisplayData;

#[component]
pub fn branch(
    branch_display_data: BranchDisplayData,
    bg_class: String,
    grid_column_start: usize,
    grid_row_start: usize,
) -> Element {
    rsx! {
        div {
            class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(grid_column_start),
            grid_row_start: Some(grid_row_start),
            div {
                class: format!(
                    "bg-neutral h-1/4 w-full border-y-1 border-secondary border-l-1 rounded-l-sm border-r-1 rounded-r-sm",
                ),
            }
            div { class: "absolute h-8 flex justify-center items-center" }
        }
    }
}