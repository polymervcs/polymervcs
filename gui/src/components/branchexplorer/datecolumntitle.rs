use chrono::{DateTime, Utc};
use dioxus::prelude::*;

#[component]
pub fn datecolumntitle(
    date: DateTime<Utc>,
    col_span: usize,
) -> Element { 
    rsx! {
        div { class: "min-w-24 odd:bg-base-100 even:bg-base-200",
            grid_column: Some(format!("span {col_span} / span {col_span}")),
            div { class: "text-center text-xs",
                { date.format("%Y-%m-%d").to_string() }
            }
        }
    }
}