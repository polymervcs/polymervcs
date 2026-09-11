use dioxus::prelude::*;

use common::client::BranchDisplayData;

#[component]
pub fn branch(
    branch_display_data: BranchDisplayData,
    bg_class: String,
    grid_column_start: usize,
    col_span: usize,
    grid_row_start: usize,
    show_as_last: bool,
) -> Element {
    let border_right = if show_as_last { "border-r-1 rounded-r-sm" } else { "" };

    rsx! {
        div {
            class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(grid_column_start),
            grid_column_end: Some(format!("span {col_span}")),
            grid_row_start: Some(grid_row_start),
            div {
                class: format!("bg-neutral h-1/4 w-full border-y-1 border-secondary {border_right}"),
            }
            div { class: "absolute h-8 flex justify-center items-center" }
        }
    }
}