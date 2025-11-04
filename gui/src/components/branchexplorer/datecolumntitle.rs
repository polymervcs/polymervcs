use dioxus::prelude::*;

#[component]
pub fn datecolumntitle(
    date: String,
    col_span: usize,
    bg_class: String,
) -> Element { 
    rsx! {
        div { class: format!("min-w-24 {}", bg_class),
            grid_column: Some(format!("span {col_span} / span {col_span}")),
            grid_row: Some(1usize),
            div { class: "text-center text-xs",
                { date }
            }
        }
    }
}