use dioxus::prelude::*;

#[component]
pub fn datecolumntitle(
    date: String,
    grid_column_start: usize,
    col_span: usize,
    bg_class: String,
) -> Element {
    rsx! {
        div { class: format!("min-w-24 py-1 {}", bg_class),
            grid_column_start: Some(grid_column_start),
            grid_column_end: Some(format!("span {col_span}")),
            grid_row: Some("1 / -1"),
            div { class: "text-center text-xs",
                { date }
            }
        }
    }
}